const assert=require('assert'),fs=require('fs'),vm=require('vm');
const tick=()=>new Promise(resolve=>setImmediate(resolve));
function element(extra={}){return {listeners:{},style:{},dataset:{},attributes:{},textContent:'',addEventListener(n,f){(this.listeners[n]??=[]).push(f)},emit(n,event={}){for(const f of this.listeners[n]||[])f(event)},setAttribute(k,v){this.attributes[k]=v},getAttribute(k){return this.attributes[k]},...extra}}
function setup(){
 const messages=[],frame={postMessage(m){messages.push(m)}},pane=element({contentWindow:frame,src:'original'});
 const feedback=element(),refresh=element(),state=element(),bar=element(),segments={};bar.querySelector=s=>segments[s]??=(element());
 const links=[0,1].map(i=>element({dataset:{index:String(i)},attributes:i===0?{'aria-current':'page'}:{}}));
 const window=element({location:{href:'http://127.0.0.1:4200/ui/local/run'}}),timers=new Map(),requests=[],sockets=[];let sequence=0;
 class WebSocket {constructor(url,protocols){this.url=url;this.protocols=protocols;sockets.push(this)}close(){if(!this.closed){this.closed=true;this.onclose?.()}}}
 const context={window,pane,links,URL:require('url').URL,WebSocket,AbortController:class{constructor(){this.signal={}}abort(){this.signal.aborted=true}},
 document:{querySelector:s=>s==='.workspace'?{dataset:{uiBase:'/ui/local/run',uiToken:'secret'}}:s==='.state'?state:bar,getElementById:id=>id==='viewer-message'?feedback:refresh},
 setTimeout(f,d){timers.set(++sequence,{f,d});return sequence},clearTimeout(id){timers.delete(id)},fetch(url,options){return new Promise(resolve=>requests.push({url,options,resolve:value=>resolve({ok:true,json:async()=>value})}))}};
 vm.createContext(context);vm.runInContext(fs.readFileSync('src/viewer/live_shell.js','utf8'),context);
 const flush=delay=>{const found=[...timers].find(([,t])=>t.d===delay);if(found){timers.delete(found[0]);found[1].f();return true}return false};
 return {context,window,pane,frame,links,messages,requests,sockets,feedback,flush,open(){sockets.at(-1).onopen();pane.emit('load')},hint(){sockets.at(-1).onmessage({data:'{"type":"resync"}'})},select(index){for(const l of links)delete l.attributes['aria-current'];links[index].attributes['aria-current']='page';context.onFileSelected();pane.emit('load')}};
}
const snapshot=revision=>({counts:[revision,0,0,0,0],closed:false,document_hash:'fixture',results:[{case_id:'1',status:'passed',revision}]});
async function main(){
 {
 const ui=setup();ui.open();ui.hint();ui.hint();ui.flush(200);assert.equal(ui.requests.length,1);assert.equal(ui.requests[0].url,'/ui/local/run/updates?document=0');
 ui.hint();ui.hint();assert.equal(ui.flush(200),false);ui.select(1);ui.requests[0].resolve(snapshot(1));await tick();assert.equal(ui.messages.filter(m=>m.type==='qar-live').length,0);
 ui.flush(200);assert.equal(ui.requests[1].url,'/ui/local/run/updates?document=1');ui.requests[1].resolve(snapshot(2));await tick();
 assert.equal(ui.messages.filter(m=>m.type==='qar-live').at(-1).state.results[0].revision,2);assert.equal(ui.pane.src,'original');
 ui.sockets[0].close();assert.equal(ui.flush(500),true);ui.sockets[1].onopen();ui.flush(200);assert.equal(ui.requests[2].url,'/ui/local/run/updates?document=1');
 ui.window.emit('pagehide');assert.equal(ui.sockets[1].closed,true);
 ui.requests[2].resolve(snapshot(3));await tick();assert.equal(ui.flush(200),false);
 ui.window.emit('pageshow',{persisted:true});ui.sockets[2].onopen();ui.flush(200);assert.equal(ui.requests[3].url,'/ui/local/run/updates?document=1');
 ui.sockets[1].onclose();assert.equal(ui.flush(500),false);
 }
 console.log('Passed: live reads are coalesced, serialized, scoped to the active file, and recovered on reconnect');
 {
 const ui=setup();ui.open();ui.flush(200);
 ui.window.emit('message',{source:ui.frame,data:{type:'qar-save',id:'1',request:'r1',payload:{status:'passed',expected_revision:1}}});
 assert.equal(ui.requests[1].options.method,'POST');ui.requests[0].resolve(snapshot(1));await tick();assert.equal(ui.messages.filter(m=>m.type==='qar-live').length,0);
 assert.equal(ui.flush(200),false);ui.requests[1].resolve({case_id:'1',status:'passed',revision:2});await tick();ui.flush(200);ui.requests[2].resolve(snapshot(2));await tick();
 assert.equal(ui.messages.filter(m=>m.type==='qar-live').at(-1).state.results[0].revision,2);assert.equal(ui.requests.filter(r=>r.options.method==='POST').length,1);
 }
 console.log('Passed: a read overtaken by a save cannot restore stale results or retry the write');
}
main().catch(error=>{console.error(error);process.exitCode=1});
