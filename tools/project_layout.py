#!/usr/bin/env python3
"""Explicit project-card layout. Keeps non-project positions and canonical IDs intact."""
import argparse, math
from pathlib import Path
import atlas
ROOT=Path(__file__).resolve().parents[1]
DX,DY,W,H=348,237,292,165
def slug(n):
 tags=[t.split('/',2)[2] for t in n['tags'] if t.startswith('tracker/project/')]
 return tags[0] if len(tags)==1 else None
def seq(n):
 return int(next(t.split('/')[-1] for t in n['tags'] if t.startswith('tracker/seq/')))
def intersects(a,b):
 return a[0]<b[2] and b[0]<a[2] and a[1]<b[3] and b[1]<a[3]
def project_cards(root):
 ns=[atlas.parse(p,root) for p in atlas.note_files(root)]
 projects={}
 for n in ns:
  key=slug(n)
  if key:
   atlas.req(n['path']==f"Notes/{key}/{n['id']}.md" and n['group']=='project-'+key,'Tracker path/group: '+n['id'])
   projects.setdefault(key,[]).append(n)
 for key,rows in projects.items():
  rows.sort(key=seq)
  atlas.req([seq(n) for n in rows]==list(range(len(rows))),'Sequence: '+key)
 return ns,projects
def reflow(root):
 ns,projects=project_cards(root);file=root/'Graph/layout.json';lay=atlas.readj(file);orig=lay['positions']
 non=[n for n in ns if not slug(n)];pos={}
 for n in non:
  k=n['path'] if n['path'] in orig else n['id']
  atlas.req(k in orig,'Non-project position missing: '+n['id']);pos[k]=orig[k]
 obstacles=[]
 for gid in {n['group'] for n in non}:
  items=[pos[n['path'] if n['path'] in pos else n['id']] for n in non if n['group']==gid]
  x=min(q['x'] for q in items)-50;y=min(q['y'] for q in items)-620
  obstacles.append((x,y,max(max(q['x'] for q in items)+W+80,x+1640),max(q['y'] for q in items)+H+90))
 rectangles=[]
 for key,rows in projects.items():
  n=len(rows);cols=min(n,7,max(2,math.ceil(math.sqrt(n*1.7))));capacity_rows=math.ceil((n+2)/cols)
  reserve_w=max((cols-1)*DX+W+100,1550)+140
  reserve_h=620+(capacity_rows-1)*DY+H+80
  rectangles.append((key,cols,capacity_rows,reserve_w,reserve_h))
 rectangles.sort(key=lambda x:(-x[4],-x[3],x[0]))
 def pack(width):
  used=list(obstacles);slots={}
  for key,cols,cap,w,h in rectangles:
   candidates=set([0]+[max(0,r[2]) for r in used if 0<=r[2]<=width-w])
   best=None
   for x in sorted(candidates):
    if x+w>width:continue
    y=0
    while True:
     hit=[r for r in used if intersects((x,y,x+w,y+h),r)]
     if not hit:break
     y=max(r[3] for r in hit)
    value=(y+h,y,x)
    if best is None or value<best[0]:best=(value,x,y)
   atlas.req(best is not None,'Cannot pack '+key)
   _,x,y=best;rect=(x,y,x+w,y+h);used.append(rect)
   slots[key]=dict(x=x+54,y=y+620,columns=cols,capacityRows=cap,rect=list(rect))
  maxx=max(r[2] for r in used);maxy=max(r[3] for r in used)
  return (max(maxx/1600,maxy/900),maxx*maxy,width),slots
 _,slots=min((pack(w) for w in (10000,11500,13000,14500)),key=lambda x:x[0])
 for key,rows in projects.items():
  s=slots[key]
  for i,n in enumerate(rows):pos[n['path']]={'x':s['x']+(i%s['columns'])*DX,'y':s['y']+(i//s['columns'])*DY}
  for other,t in slots.items():atlas.req(key==other or not intersects(s['rect'],t['rect']),'Project reserved overlap')
 lay['positions']=pos;lay['project_slots']=slots;atlas.write(file,atlas.dump(lay));return slots
def append(root,id):
 ns,projects=project_cards(root);file=root/'Graph/layout.json';lay=atlas.readj(file)
 row=next((n for n in ns if n['id']==id),None);atlas.req(row is not None and slug(row),'Not a project card')
 key=slug(row);slot=lay.get('project_slots',{}).get(key);atlas.req(slot is not None,'Run explicit reflow to allocate new project')
 i=seq(row);atlas.req(i<slot['columns']*slot['capacityRows'],'Project reserve filled; run explicit reflow')
 p={'x':slot['x']+(i%slot['columns'])*DX,'y':slot['y']+(i//slot['columns'])*DY}
 allpos=lay['positions'];r=(p['x']-12,p['y']-12,p['x']+W+12,p['y']+H+12)
 for q in ns:
  if q['id']==id:continue
  at=allpos.get(q['path'],allpos.get(q['id']))
  if at:atlas.req(not intersects(r,(at['x'],at['y'],at['x']+W,at['y']+H)),'Slot collision; preserve manual layout and explicitly reflow')
 allpos[row['path']]=p;atlas.write(file,atlas.dump(lay));return p
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--vault',required=True,type=Path);sub=p.add_subparsers(dest='cmd',required=True);sub.add_parser('reflow');a=sub.add_parser('append');a.add_argument('id');a=p.parse_args()
 print(reflow(a.vault.resolve()) if a.cmd=='reflow' else append(a.vault.resolve(),a.id))
