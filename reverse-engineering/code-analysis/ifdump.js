// ifdump.js <first> <last> [G|A]: disassembly of the context interface slots, padding and prologue noise removed.
const {execFileSync}=require('child_process');const fs=require('fs');const [a,b,w='G']=process.argv.slice(2);
for(const l of fs.readFileSync(__dirname+'/../SGA-INTERFACE.md','utf8').split('\n')){const m=l.match(/^(\d+) (14[0-9a-f]{7}) (14[0-9a-f]{7})/);if(!m||+m[1]<+a||+m[1]>+b)continue;
const at=w==='G'?m[2]:m[3];const o=execFileSync(__dirname+'/dis.sh',[at,'420']).toString().split('\n');console.log(`== ${m[1]} ${at}`);
for(const x of o){const s=x.replace(/^\s*[0-9a-f]+:\s*/,'').replace(/#.*/,'').trim();if(/^int3/.test(s))break;if(!s||/^(push|pop|nop)/.test(s))continue;
const c=s.match(/^(callq?|jmpq?|j\w+)\s+0x([0-9a-f]+)$/);console.log('  '+(c?c[1]+' '+(BigInt.asUintN(64,BigInt('0x'+at)+BigInt('0x'+c[2]))).toString(16):s.replace(/\s+/g,' ')));if(/^ret/.test(s)&&!/j\w+ /.test(o.slice(0,3).join()))break}}
