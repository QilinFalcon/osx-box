// Reads the system registry straight from the machine code of the eight registration functions of this exe.
// Output line: registration function, kind, mode, stage, registered function, name hash.
const fs=require('fs');
const {spawnSync}=require('child_process');
const sources=[['1458a1490','1458a2473','shutdown?'],['14589f400','14589f71b','init'],['14589f720','14589fdd4','init'],['14589fde0','1458a04ce','shutdown?'],['1458a2480','1458a367f','init'],['1458a04d0','1458a148d','shutdown?'],['14589f120','14589f1eb','update1'],['14589f200','14589f3c5','update2']];
const registerInit='141bb1cf0',registerShutdown='141bb1c30',registerUpdate='141bb1b00',beginGroup='141bb1b60',selectList='14589f1f0';
const stageAddress='147127460',modeAddress='147127464',secondModeAddress='147127468';
const wide={eax:'rax',ecx:'rcx',edx:'rdx',ebx:'rbx',esi:'rsi',edi:'rdi',ebp:'rbp'};for(let i=8;i<16;i++)wide['r'+i+'d']='r'+i;
const register=name=>wide[name]||name;
const exe=fs.openSync('g.exe','r');
// Follows jump stubs to the real function. .text starts at 0x140001000, file offset 0x400.
const realFunction=address=>{const bytes=Buffer.alloc(5);for(let i=0;i<8;i++){fs.readSync(exe,bytes,0,5,address-0x140001000+0x400);if(bytes[0]!==0xe9)break;address+=5+bytes.readInt32LE(1)}return address};
const rows=[];
for(const [start,end,kind] of sources){
  const text=spawnSync('objdump',['-d','--no-show-raw-insn','--start-address=0x'+start,'--stop-address=0x'+end,'g.exe'],{encoding:'utf8',maxBuffer:1<<26}).stdout;
  const values={};let mode='',stage='';
  const read=operand=>operand[0]==='$'?BigInt.asUintN(64,operand[1]==='-'?-BigInt(operand.slice(2)):BigInt(operand.slice(1))):values[register(operand.slice(1))];
  const setMode=value=>{mode=kind==='shutdown?'?'s'+value:String(value)};
  for(const line of text.split('\n')){
    const parts=line.match(/^\s*[0-9a-f]+:\s+(\w+)\s*(.*)$/);if(!parts)continue;
    const [,op,rest]=parts;const target=(rest.match(/# 0x([0-9a-f]+)/)||[])[1];const operands=rest.replace(/\s*[#<].*$/,'').split(/,\s*(?![^(]*\))/);
    if(/^(call|jmp)/.test(op)){
      const callee=(operands[0].match(/^0x([0-9a-f]+)/)||[])[1];const first=values.rcx,second=values.rdx;const hash=v=>Number(v&0xffffffffn).toString(16).padStart(8,'0');
      if(callee===registerInit||callee===registerShutdown||callee===registerUpdate)rows.push([start,kind,mode,stage,first===undefined?'?':realFunction(Number(first)).toString(16),second===undefined?'?':hash(second)]);
      else if(callee===beginGroup)rows.push([start,kind,mode,stage,'(group)',hash(first)]);
      else if(callee===selectList)mode='u'+first;
      if(op.startsWith('call'))for(const r of ['rax','rcx','rdx','r8','r9','r10','r11'])delete values[r];
      continue;}
    if(op.startsWith('lea')&&target){values[register(operands[1].slice(1))]=BigInt('0x'+target);continue;}
    if(op.startsWith('xor')&&operands[0]===operands[1]){values[register(operands[0].slice(1))]=0n;continue;}
    if(op.startsWith('mov')&&operands.length===2){
      const value=read(operands[0]);
      if(target){if(value===undefined)continue;
        if(target===stageAddress){stage=Number(value&0xffffffffn);if(op==='movq')setMode(value>>32n);}
        else if(target===modeAddress||target===secondModeAddress)setMode(value&0xffffffffn);
      }else if(operands[1][0]==='%'){const name=register(operands[1].slice(1));if(value===undefined)delete values[name];else values[name]=value;}
    }}}
fs.writeFileSync('skeleton.tsv',rows.map(r=>r.join('\t')).join('\n')+'\n');console.log('registry entries',rows.length);
