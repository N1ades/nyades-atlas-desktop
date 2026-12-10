"""Build a new fictional Atlas vault. Never opens or copies a real vault."""
from pathlib import Path
import argparse
import atlas, project_layout

def create(destination):
    root=Path(destination).resolve()
    if root.exists(): raise FileExistsError("Choose a new folder")
    root.mkdir(parents=True)
    groups=[dict(id="project-alpha",title="Alpha · package",subtitle="Fictional release gate",color="#7994b7"),
            dict(id="project-beta",title="Beta · interface",subtitle="Fictional UI iteration",color="#9b86a9"),
            dict(id="reference",title="Reference",subtitle="Shared notes",color="#6d9385")]
    notes=[];edges=[]
    def chain(slug, rows):
        prev=None
        for i,(typ,status,title,summary,extra) in enumerate(rows):
            nid=f"track-{slug}" if i==0 else f"track-{slug}-{i:03d}-{typ}"
            tags=["tracker",f"tracker/project/{slug}",f"tracker/type/{typ}",f"tracker/status/{status}","tracker/date/2026-01-01",f"tracker/seq/{i:04d}",f"tracker/at/2026-01-01T12:{i:02d}:00Z"]+extra
            notes.append(dict(id=nid,title=title,group=f"project-{slug}",kind={"project":"map","request":"idea","evidence":"evidence"}.get(typ,"idea"),tags=tags,summary=summary,source="",time="",url="",path=f"Notes/{slug}/{nid}.md",x=(100 if slug=="alpha" else 880)+(i%2)*348,y=200+(i//2)*237,body=summary))
            if prev: edges.append({"from":prev,"to":nid,"type":"related"})
            prev=nid
    chain("alpha",[
      ("project","recorded","Alpha release","A fictional package release.",[]),
      ("request","requested","Prepare package","Owner asks for the next stable release.",["tracker/user-request"]),
      ("blocker","blocked","Package runner missing","Build needs an available runner.",[]),
      ("evidence","verified","UI preview verified","The fictional preview opens; package not verified.",[]),
      ("next","blocked","Package still blocked","Resolve runner and verify package output.",[])])
    chain("beta",[
      ("project","recorded","Beta interface","A fictional interface iteration.",[]),
      ("request","requested","Improve keyboard focus","Owner requests clear focus.",["tracker/user-request"]),
      ("blocker","blocked","Focus hidden","Old keyboard focus was obscured.",[]),
      ("evidence","verified","Focus now visible","Fictional exact focus test passes.",["tracker/supersedes-track-beta-002-blocker"]),
      ("next","waiting","Review responsive mockup","Await optional owner feedback.",[]),
      ("work","active","Polish navigation","Next scoped work remains in progress.",[])])
    notes.append(dict(id="review-checklist",title="Review checklist",group="reference",kind="reference",tags=["process"],summary="Check current evidence, not just a green badge.",source="",time="",url="",path="Notes/review-checklist.md",x=1660,y=200,body="Use small scoped checks. Preserve prior evidence and open gates."))
    edges.extend([{"from":"track-beta-003-evidence","to":"review-checklist","type":"supports"},{"from":"track-alpha-003-evidence","to":"review-checklist","type":"related"},{"from":"track-alpha","to":"track-beta","type":"related"}])
    atlas.emit_sources(dict(schemaVersion=1,groups=groups,notes=notes,edges=edges),root)
    layout=atlas.readj(root/"Graph/layout.json")
    layout["project_slots"]={k:dict(x=x,y=200,columns=2,capacityRows=4,rect=[x-54,135,x+690,1140]) for k,x in (("alpha",100),("beta",880))}
    atlas.write(root/"Graph/layout.json",atlas.dump(layout))
    graph=atlas.derive(root)
    print(f"Fictional vault: {root} ({len(graph['notes'])} cards)")
    return root

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--destination",required=True)
    create(parser.parse_args().destination)
