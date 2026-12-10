const trackTag=AtlasStream.trackTag;
function stateOf(n){
 const proof=AtlasStream.obsoleteProof(n,graph.notes);
 if(proof){const status=AtlasStream.status('obsolete');return {...status,description:status.description+' Основание: '+proof.title}}
 if(AtlasStream.userRequest(n))return AtlasStream.status('user-request');
 const row=trackTag(n,'type')==='project'?(AtlasStream.projectContext(n,graph.notes)?.stage||n):n;
 return AtlasStream.status(trackTag(row,'status'));
}
function stateMark(s,full=false){const mark=node('span','atlasState '+s.tone);mark.title=s.description;mark.setAttribute('aria-label','Статус: '+s.label);mark.setAttribute('role','img');mark.append(node('span','stateGlyph',s.symbol));if(full)mark.append(node('span','stateWord',s.label));return mark}
