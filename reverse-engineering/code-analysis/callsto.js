// callsto.js <function address>: every direct call or jump to it, with the calling function and its labels
const fs=require('fs'),b=fs.readFileSync(__dirname+'/../game_scarlett_master.original.exe'),S=0x140001000,O=0x400,N=0x145f41000-S,T=parseInt(process.argv[2],16);
const lab={};for(const f of ['function-names.tsv','engine-labels.tsv'])for(const l of fs.readFileSync(__dirname+'/../tables/'+f,'utf8').split('\n')){const p=l.split('\t');const k=p[0].replace(/^0x/,'');lab[k]=(lab[k]??'')+' '+p.slice(1).join(' ').slice(0,90)}
const pe=b.readUInt32LE(0x3c),n=b.readUInt16LE(pe+6),sz=b.readUInt16LE(pe+20);let pd=null;for(let i=0;i<n;i++){const h=pe+24+sz+40*i;if(b.toString('latin1',h,h+6)=='.pdata')pd=[b.readUInt32LE(h+20),b.readUInt32LE(h+8)]}const F=[];for(let i=0;i<pd[1];i+=12)F.push([b.readUInt32LE(pd[0]+i),b.readUInt32LE(pd[0]+i+4)]);
const fn=a=>{a-=0x140000000;let l=0,h=F.length-1;while(l<h){const m=(l+h+1)>>1;F[m][0]<=a?l=m:h=m-1}return F[l][0]<=a&&a<F[l][1]?(F[l][0]+0x140000000).toString(16):'?'};
for(let i=O;i<O+N-5;i++)if((b[i]===0xe8||b[i]===0xe9)&&S+i-O+5+b.readInt32LE(i+1)===T){const at=S+i-O,f=fn(at);if(f!='?')console.log(at.toString(16),f,(lab[f]??'').trim())}
