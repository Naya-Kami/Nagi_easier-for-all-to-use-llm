// Local WebView test. Real Rust index, simulated SAF and HTTPS/verification callbacks.
const {chromium} = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawn} = require('node:child_process');
const {randomUUID} = require('node:crypto');
const dir = fs.mkdtempSync(path.join(process.env.CAPTURES || os.tmpdir(), 'nagi-transfer-'));
console.log(dir);
const rust = spawn('./target/debug/examples/bridge', [dir]);
const queue = [];
require('node:readline').createInterface({input:rust.stdout}).on('line',line=>queue.shift()(JSON.parse(line)));
const dispatch = data=>new Promise(resolve=>{
  queue.push(resolve);
  rust.stdin.write(JSON.stringify(data)+'\n');
});
async function main(){
  const browser=await chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--no-sandbox']});
  const page=await browser.newPage({viewport:{width:390,height:844},hasTouch:true});
  page.setDefaultTimeout(Number(process.env.NAGI_TEST_TIMEOUT) || 5500);
  const errors=[];
  page.on('pageerror',e=>{errors.push(e.message);console.error(e)});
  const setup={total:2740937888,bytes:0,free:8200000000,reserve:64000000,ram:8100000000};
  let pending=null, requests=0, pick, importCount=0;
  const reply=(n,value)=>page.evaluate(([n,v])=>window.receive(n,JSON.stringify(v)),[n,value]);
  const emit=(n,tot=setup.total,verify=false)=>page.evaluate(args=>window.transferProgress(...args),[n,tot,verify]);
  await page.exposeFunction('hostCancel',async()=>{
    if(!pending)return;
    const task=pending;
    pending=null;
    await reply(task.n,{failure:'中止しました'});
  });
  await page.exposeFunction('host',async(n,raw)=>{
    const a=JSON.parse(raw);
    a.fourB=true;
    if (a.op==='menu'||a.op==='storage') Object.assign(a,{setup,free:setup.free});
    if (a.op==='pick')return reply(n,pick);
    if (a.op==='discard4B') {setup.bytes=0;return reply(n,{})}
    if (a.op==='download4B'||a.op==='register') {
      assert.equal(pending,null);
      if(a.op==='download4B')requests++;else importCount++;
      pending={n,a};
      return;
    }
    if (a.op==='send')Object.assign(a,{id:randomUUID(),time:Date.now()});
    return reply(n,await dispatch(a));
  });
  await page.addInitScript(()=>window.Native={
    setup4B:()=>true,images:()=>true,version:()=>'1.3.1',cancelTransfer:()=>window.hostCancel(),
    perform:(n,raw)=>window.host(n,raw),
  });
  await page.route('https://nagi.invalid/**',route=>route.fulfill({path:path.resolve('assets',path.basename(route.request().url()))}));
  const click=async act=>((await page.locator('#panel').isVisible()) ? page.locator('#panel') : page).locator('button[data-act="'+act+'"]:visible').first().click();
  const mode=value=>page.waitForSelector('#panel[data-mode="'+value+'"]:visible');
  const shot=async name=>{
    await page.waitForTimeout(280);
    await page.screenshot({path:path.join(dir,name+'.png')});
  };
  const back=()=>page.evaluate(()=>window.back());
  const waitPending=async()=>{
    await page.waitForFunction(()=>!!document.querySelector('#transferBar'));
    for(let i=0;i<20&&!pending;i++)await page.waitForTimeout(20);
    assert(pending);
  };
  const overflow=async()=>assert(await page.evaluate(()=>Array.from(document.querySelectorAll('#panel,#panel .scroll,#startScroll')).every(e=>e.scrollWidth<=e.clientWidth+1)));
  try{
    await page.goto('https://nagi.invalid/index.html');
    await page.waitForSelector('[data-act="four"]');
    await shot('Menu');
    await click('four');await mode('setup');await shot('Setup');
    await click('getFour');await mode('downloading');await waitPending();
    setup.bytes=2213456789;
    await emit(setup.bytes);
    assert.equal(await page.textContent('#transferPercent'),'80%');
    await shot('Downloading');
    await back();await mode('setup');
    assert.equal(await page.textContent('[data-act="getFour"]'),'ダウンロードを再開');
    assert.equal(requests,1);
    await page.reload();
    await page.waitForSelector('button[data-act="four"]');
    assert.match(await page.textContent('button[data-act="four"]'),/再開/);
    setup.free=130000000;
    await click('four');await mode('setup');
    assert(await page.isDisabled('[data-act="getFour"]'));
    await shot('NoSpace');
    await click('storage');await mode('storage');await click('discardFour');await mode('discard');
    await click('cancel');await mode('storage');
    assert.equal(setup.bytes,2213456789);
    await click('close');setup.free=3000000000;setup.ram=4000000000;
    await click('four');await mode('setup');
    for (const [width,height] of [[320,568],[844,390],[280,600],[360,282],[768,1024],[390,844]]) {
      await page.setViewportSize({width,height});await overflow();
    }
    await shot('Resume');
    await click('getFour');await mode('downloading');await waitPending();
    const fail=pending;pending=null;
    await reply(fail.n,{failure:'通信が中断されました。'});
    await mode('setup');
    assert.match(await page.textContent('[role=alert]'),/中断/);
    await click('discardFour');await mode('discard');await click('discardYes');await mode('setup');
    assert.equal(setup.bytes,0);
    setup.bytes=setup.total;setup.free=180000000;setup.ram=8000000000;
    await click('close');await click('four');await mode('setup');
    assert.equal(await page.textContent('[data-act="getFour"]'),'確認して使う');
    await click('getFour');await mode('downloading');await waitPending();
    await emit(1024000000,setup.total,true);await shot('Verifying');
    assert.match(await page.textContent('#transferStage'),/検証中/);
    const ok=pending;pending=null;setup.bytes=0;
    const id=randomUUID();
    await reply(ok.n,await dispatch({...ok.a,op:'register',id,preferred:true,downloaded:true,type:'chat',name:'Qwen3.5 4B',size:setup.total}));
    await page.waitForSelector('.tile');await page.fill('#input','書きかけの文章');
    await click('example');await mode('draft');await click('cancel');
    assert.equal(await page.inputValue('#input'),'書きかけの文章');
    await click('example');await mode('draft');await click('appendText');
    assert.match(await page.inputValue('#input'),/^書きかけの文章\n春の京都/);
    await click('models');await click('register');await mode('register');
    pick={file:'sample.gguf',size:4000000000,free:1000000000,reserve:setup.reserve};
    await click('pick');await page.waitForSelector('#filename.transferError');
    assert(await page.isDisabled('#install'));
    pick={...pick,file:'image.safetensors'};await click('pick');
    await page.waitForFunction(()=>document.querySelector('#filename').textContent.includes('.gguf'));
    pick={...pick,file:'Qwen3.5 4B.gguf',size:400000000};
    await click('pick');await page.waitForFunction(()=>document.querySelector('#name').value==='Qwen3.5 4B');
    await click('install');assert.equal(importCount,0);
    await page.setViewportSize({width:360,height:720});
    await page.fill('#name','2つ目のモデル');await click('install');await waitPending();
    const cancelBottom=()=>page.evaluate(()=>document.querySelector('[data-act="stopTransfer"]').getBoundingClientRect().bottom);
    const before=await cancelBottom();
    await emit(111111111,pick.size);
    const after=await cancelBottom();
    assert(after<=721 && Math.abs(after-before)<=1);
    assert(await page.isEnabled('#panel .panelHead [data-act="close"]'));
    assert(await page.isDisabled('#name'));
    await click('stopTransfer');
    await page.waitForSelector('#install:enabled');assert.equal(await page.inputValue('#name'),'2つ目のモデル');
    await click('install');await waitPending();
    await click('close');
    await page.waitForSelector('#install:enabled');assert.equal(await page.inputValue('#name'),'2つ目のモデル');
    await click('install');await waitPending();
    const reg=pending;pending=null;
    await reply(reg.n,await dispatch({...reg.a,id:randomUUID(),size:pick.size}));
    await page.waitForFunction(()=>document.querySelector('#model').textContent==='2つ目のモデル');
    assert.equal(await page.inputValue('#input'),'');
    await page.fill('#input','別の下書き');
    await click('models');await click('select');
    await page.waitForFunction(()=>document.querySelector('#model').textContent==='Qwen3.5 4B');
    assert.match(await page.inputValue('#input'),/^書きかけの文章/);
    await page.fill('#input','質問');await click('send');await page.waitForSelector('#progress');
    await page.evaluate(()=>{
      window.stream(busy,2,'未保存の応答');
      window.done(JSON.stringify({failure:'保存できませんでした。'}));
    });
    assert.equal(await page.locator('#progress').count(),0);
    assert.equal(await page.textContent('.assistant .body'),'未保存の応答');
    assert.match(await page.textContent('.assistant .actions'),/未保存/);
    assert.deepEqual(errors,[]);
    console.log('Download, resume, no-space, pause, discard, verification, import and draft checks OK');
  }finally{await browser.close();rust.kill()}
}
main().catch(e=>{console.error(e);process.exit(1)});
