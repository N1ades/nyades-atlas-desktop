function stateOf(n){return AtlasStream.cardStatus(n,graph.notes)}
function stateMark(s,full=false){const mark=node('span','atlasState '+s.tone);mark.title=s.description;mark.setAttribute('aria-label','Статус: '+s.label);mark.setAttribute('role','img');mark.append(node('span','stateGlyph',s.symbol));if(full)mark.append(node('span','stateWord',s.label));return mark}
