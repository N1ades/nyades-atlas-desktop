'use strict';
(function(scope){
 const key='atlas.renderer.v1';
 const read=(storage)=>{try{return (storage||scope.localStorage).getItem(key)==='dom'?'dom':'gpu'}catch{return 'gpu'}};
 const write=(mode,storage)=>{if(mode!=='gpu'&&mode!=='dom')throw new RangeError('Unknown renderer');try{(storage||scope.localStorage).setItem(key,mode)}catch{}return mode};
 const api=Object.freeze({read,write});scope.AtlasRendererPreference=api;if(typeof module!=='undefined'&&module.exports)module.exports=api;
})(globalThis);
