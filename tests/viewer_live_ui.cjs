// node tests/viewer_live_ui.cjs — autosave and conflict rules without DOM dependencies.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const tick = () => new Promise(resolve => setImmediate(resolve));
function element(extra = {}) {
  return {value:'',disabled:false,hidden:false,textContent:'',listeners:{},attributes:{},
    setAttribute(name,value){this.attributes[name]=value;},
    addEventListener(name,handler){this.listeners[name]=handler;},append(){},...extra};
}
function setup(saved) {
  const controls = Object.fromEntries(['edit-status','edit-comment','pass-result','fail-result','review-result','review-panel','editor-message','use-latest','replace-draft','live-comment','pre'].map(name=>[name,element()]));
  controls['edit-status'].options=['','passed','failed','skipped','blocked','not_run'].map(value=>({value}));
  controls['review-panel'].querySelector=selector=>controls[selector.replace('.','')];
  controls['live-comment'].append=button=>{controls.discard=button;};
  const row=element({dataset:{id:'123',result:JSON.stringify(saved)},querySelector(selector){return controls[selector.slice(1)];},contains(target){return Object.values(controls).includes(target);}});
  const messages=[];
  const parent={postMessage(message){messages.push(message);}};
  const window=element({parent});
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../src/viewer/live_document.js'),'utf8'),{
    document:{querySelector(){return {dataset:{sourceHash:'fixture'}}},querySelectorAll(){return [row]},createElement(){return element()}},window,
    crypto:{getRandomValues(values){values.fill(1);return values;}},setTimeout(){return 1},clearTimeout(){},
  });
  function latest(type){return messages.filter(message=>message.type===type).slice(-1)[0];}
  function reply(message,value,error){window.listeners.message({source:parent,data:{type:'qar-reply',request:message.request,value,error}});}
  function blur(target=null){controls['edit-comment'].listeners.blur({relatedTarget:target});row.listeners.focusout({relatedTarget:target});}
  return {controls,messages,parent,window,row,latest,reply,blur};
}
async function main(){
  {
    const ui=setup({status:'passed',details:null,revision:1,attribution:{writer:{name:'Alice',email:'alice@example.invalid',kind:'human'},updated_at:'2026-11-20T10:00:00.000000Z',source:'self_declared'}});
    assert.ok(ui.controls['edit-status'].title.includes('Last updated by Alice'));
    ui.controls['edit-comment'].value='Only the comment changes';ui.blur();
    assert.equal(ui.latest('qar-save').payload.status,'passed');
    assert.equal(ui.latest('qar-save').payload.attribution,undefined);
  }
  console.log('Passed: authorship is shown on demand and normal writes cannot submit it');
  {
    const ui=setup(null);
    assert.equal(ui.controls['edit-status'].value,'');
    assert.equal(ui.controls['edit-status'].options[1].hidden,true);
    ui.controls['pass-result'].listeners.click();
    const sent=ui.latest('qar-save');assert.equal(sent.payload.status,'passed');assert.equal(sent.payload.expected_revision,null);
    ui.reply(sent,{status:'passed',details:null,revision:1});await tick();
    assert.equal(ui.row.dataset.status,'passed');
    assert.equal(ui.controls['edit-status'].value,'passed');
    assert.equal(ui.controls['edit-status'].options[1].hidden,false);
    ui.controls['pass-result'].listeners.click();assert.equal(ui.messages.filter(m=>m.type==='qar-save').length,1);
    ui.controls['edit-status'].value='failed';ui.controls['edit-status'].listeners.change();
    assert.equal(ui.latest('qar-save').payload.expected_revision,1);assert.equal(ui.latest('qar-save').payload.status,'failed');
  }
  console.log('Passed: pass/fail save immediately with the observed revision; unchanged status is a no-op');
  {
    const ui=setup({status:'failed',details:null,revision:7});
    assert.equal(ui.controls['edit-status'].value,'failed');
    assert.equal(ui.controls['edit-status'].attributes['aria-label'],'Status for case 123: failed');
    ui.controls['edit-status'].value='passed';ui.controls['edit-status'].listeners.change();
    const sent=ui.latest('qar-save');assert.equal(sent.payload.status,'passed');assert.equal(sent.payload.expected_revision,7);
    ui.reply(sent,{status:'passed',details:null,revision:8});await tick();
    assert.equal(ui.row.dataset.status,'passed');
  }
  console.log('Passed: existing results open as a labeled dropdown and can change to pass');
  {
    const saved={status:'failed',details:{comment:'Keep this',defect:'BUG-7'},revision:3};
    const ui=setup(saved);
    ui.controls['edit-status'].value='not_run';ui.controls['edit-status'].listeners.change();
    const sent=ui.latest('qar-save');assert.equal(sent.payload.status,'not_run');assert.equal(sent.payload.expected_revision,3);
    assert.equal(sent.payload.details.comment,'Keep this');assert.equal(sent.payload.details.defect,'BUG-7');
    ui.reply(sent,{status:'not_run',details:sent.payload.details,revision:4});await tick();
    assert.equal(ui.row.dataset.status,'not-run');assert.equal(ui.controls['edit-status'].value,'');
    assert.equal(ui.controls['edit-status'].options[1].hidden,true);
    const restored=setup({status:'not_run',details:sent.payload.details,revision:4});
    assert.equal(restored.controls['edit-comment'].value,'Keep this');
    restored.controls['edit-comment'].value='Still not run';restored.blur();
    const comment=restored.latest('qar-save');assert.equal(comment.payload.status,'not_run');assert.equal(comment.payload.expected_revision,4);
    restored.reply(comment,{status:'not_run',details:comment.payload.details,revision:5});await tick();
    restored.controls['pass-result'].listeners.click();assert.equal(restored.latest('qar-save').payload.expected_revision,5);
    assert.equal(restored.latest('qar-save').payload.details.comment,'Still not run');
  }
  console.log('Passed: reset retains comments and revisions, restores shortcuts, and survives reload');
  {
    const ui=setup({status:'failed',details:{comment:'Old',defect:'BUG-1'},revision:2});
    ui.controls['edit-comment'].value='My draft';ui.blur();
    const sent=ui.latest('qar-save');assert.equal(sent.payload.expected_revision,2);assert.equal(sent.payload.details.defect,'BUG-1');
    assert.equal(ui.messages.filter(m=>m.type==='qar-save').length,1);
    ui.reply(sent,null,{code:'revision_conflict',message:'Changed elsewhere'});await tick();
    assert.equal(ui.controls['edit-comment'].value,'My draft');ui.blur();
    assert.equal(ui.messages.filter(m=>m.type==='qar-save').length,1);
    ui.controls['review-result'].listeners.click();
    ui.reply(ui.latest('qar-review'),{closed:false,result:{status:'blocked',execution_source:'automation',details:{comment:'Another tester',defect:'BUG-2'},revision:3}});await tick();
    assert.equal(ui.controls['edit-comment'].value,'My draft');
    ui.controls['replace-draft'].onclick();
    const replacement=ui.latest('qar-save');assert.equal(replacement.payload.expected_revision,3);assert.equal(replacement.payload.details.defect,'BUG-2');assert.equal(replacement.payload.details.comment,'My draft');
    assert.equal(replacement.payload.status,'blocked');
    ui.reply(replacement,{status:'blocked',execution_source:'automation',details:replacement.payload.details,revision:4});await tick();
    assert.match(ui.controls['edit-status'].title,/Execution source: automation/);
    assert.equal(ui.latest('qar-dirty').dirty,false);ui.blur();
    assert.equal(ui.messages.filter(m=>m.type==='qar-save').length,2);
  }
  console.log('Passed: comment blur saves once, retains details, and conflicts require review');
  {
    const ui=setup({status:'passed',details:'Saved',revision:1});
    ui.controls['edit-comment'].value='Discard me';
    let prevented=false;ui.controls.discard.listeners.pointerdown({preventDefault(){prevented=true;}});
    assert.equal(prevented,true);ui.blur(ui.controls.discard);ui.controls.discard.onclick();
    assert.equal(ui.latest('qar-save'),undefined);assert.equal(ui.controls['edit-comment'].value,'Saved');
    ui.controls['edit-comment'].value='New failure';ui.blur(ui.controls['fail-result']);ui.controls['fail-result'].listeners.click();
    assert.equal(ui.latest('qar-save').payload.status,'failed');assert.equal(ui.latest('qar-save').payload.details,'New failure');
    assert.equal(ui.messages.filter(m=>m.type==='qar-save').length,1);
  }
  console.log('Passed: discard does not autosave; status clicks combine the comment and status');
  {
    const ui=setup(null);ui.controls['edit-comment'].value='Needs status';ui.blur();
    assert.equal(ui.latest('qar-save'),undefined);assert.equal(ui.controls['editor-message'].textContent,'Choose a status first.');
    ui.controls['edit-status'].value='skipped';ui.controls['edit-status'].listeners.change();
    assert.equal(ui.latest('qar-save').payload.status,'skipped');assert.equal(ui.latest('qar-save').payload.details.comment,'Needs status');
    ui.reply(ui.latest('qar-save'),{status:'skipped',details:{comment:'Needs status'},revision:1});await tick();
    ui.controls['edit-status'].value='blocked';ui.controls['edit-status'].listeners.change();
    assert.equal(ui.latest('qar-save').payload.status,'blocked');assert.equal(ui.latest('qar-save').payload.expected_revision,1);
  }
  console.log('Passed: other statuses save immediately; a comment alone waits for a status');
  {
    const ui=setup({status:'passed',details:['opaque',42],revision:1});
    assert.equal(ui.controls['edit-comment'].disabled,true);ui.controls['fail-result'].listeners.click();
    assert.equal(JSON.stringify(ui.latest('qar-save').payload.details),'["opaque",42]');
    ui.window.listeners.message({source:ui.parent,data:{type:'qar-run-state',closed:true}});
    assert.equal(ui.controls['pass-result'].disabled,true);
    const closed=setup(null);closed.window.listeners.message({source:closed.parent,data:{type:'qar-run-state',closed:true}});
    closed.controls['pass-result'].listeners.click();assert.equal(closed.latest('qar-save'),undefined);
    const unsafe=setup({status:'passed',details:null,revision:9007199254740992});
    assert.equal(unsafe.controls['fail-result'].disabled,true);unsafe.controls['fail-result'].listeners.click();assert.equal(unsafe.latest('qar-save'),undefined);
  }
  console.log('Passed: opaque details survive status edits; closed runs and unsafe revisions cannot write');
  {
    const ui=setup({case_id:'123',status:'passed',details:'Old',revision:1});
    const live=result=>ui.window.listeners.message({source:ui.parent,data:{type:'qar-live',state:{closed:false,document_hash:'fixture',results:[result]}}});
    live({case_id:'123',status:'failed',details:'Remote',revision:2});
    assert.equal(ui.controls['edit-status'].value,'failed'); assert.equal(ui.controls['edit-comment'].value,'Remote');
    assert.equal(ui.latest('qar-save'),undefined);
    ui.controls['edit-comment'].value='My draft';ui.controls['edit-comment'].listeners.input();
    live({case_id:'123',status:'passed',details:'Another writer',revision:3});
    assert.equal(ui.controls['edit-comment'].value,'My draft');assert.equal(ui.controls['review-result'].hidden,false);
    ui.controls['pass-result'].listeners.click();assert.equal(ui.latest('qar-save'),undefined);
    ui.controls['review-result'].listeners.click();
    ui.reply(ui.latest('qar-review'),{closed:false,result:{case_id:'123',status:'passed',details:'Another writer',revision:3}});await tick();
    ui.controls['replace-draft'].onclick();
    assert.equal(ui.latest('qar-save').payload.expected_revision,3);assert.equal(ui.latest('qar-save').payload.details,'My draft');
  }
  console.log('Passed: live updates refresh clean rows and preserve conflicting drafts until explicit review');
  {
    const ui=setup({case_id:'123',status:'passed',details:'Old',revision:1});
    ui.controls['edit-comment'].value='Draft';
    ui.window.listeners.message({source:ui.parent,data:{type:'qar-live',state:{closed:true,document_hash:'fixture',results:[]}}});
    assert.equal(ui.controls['edit-comment'].value,'Draft');assert.equal(ui.controls['pass-result'].disabled,true);
    const changed=setup(null);
    changed.window.listeners.message({source:changed.parent,data:{type:'qar-live',state:{closed:false,document_hash:'different',results:[]}}});
    changed.controls['pass-result'].listeners.click();assert.equal(changed.latest('qar-save'),undefined);
    assert.equal(changed.controls['edit-comment'].disabled,true);
  }
  console.log('Passed: live closure and local source replacement disable writes without discarding drafts');

}
main().catch(error=>{console.error(error);process.exitCode=1});
