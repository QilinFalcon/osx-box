// ttpf.js <game folder> [out.tsv]: checks and summarizes the RDS5 streamed-texture files.
// Index entry (u64): 0-25 file offset/256, 26-29 compression code, 30-51 unpacked offset/4096, 52-63 bytes of padding after the data.
// From 0x144FFD520 (reader) and 0x140F435F0 (open).
const fs=require('fs'),cp=require('child_process');const root=process.argv[2];
const files=cp.execFileSync('find',[root,'-iname','*.ttpf']).toString().trim().split('\n').sort();
const T={};let bad=0,P=0,U=0,N=0;const rows=['file\tentries\tpacked\tunpacked'];
for(const f of files){const fd=fs.openSync(f,'r'),h=Buffer.alloc(16);fs.readSync(fd,h,0,16,0);if(h.toString('latin1',0,4)!=='RDS5'){console.log('not RDS5',f);bad++;continue}
 const n=h.readUInt32LE(4),q=h.readBigUInt64LE(8),total=Number(q&((1n<<40n)-1n)),b=Buffer.alloc(8*n);fs.readSync(fd,b,0,8*n,16);const size=fs.fstatSync(fd).size;fs.closeSync(fd);
 const e=[...Array(n)].map((_,i)=>{const v=b.readBigUInt64LE(8*i);return{off:Number(v&0x3ffffffn)*256,code:Number(v>>26n&15n),un:Number(v>>30n&0x3fffffn)*4096,pad:Number(v>>52n)}});
 const err=[];if(e[n-1].off!==size)err.push('end offset');if(e[n-1].un!==total)err.push('unpacked total '+e[n-1].un+' vs '+total);
 for(let i=0;i<n-1;i++){const p=e[i+1].off-e[i].off-e[i].pad,u=e[i+1].un-e[i].un;if(p<=0||u<=0){err.push('entry '+i);break}const t=T[e[i].code]??={n:0,p:0,u:0,max:0};t.n++;t.p+=p;t.u+=u;t.max=Math.max(t.max,u);P+=p;U+=u;N++}
 if(err.length){bad++;console.log(f.split('/').pop(),err.join(', '))}rows.push([f.slice(root.length+1),n-1,size,total].join('\t'))}
console.log(files.length,'files,',N,'pieces, packed',(P/1e9).toFixed(1),'GB, unpacked',(U/1e9).toFixed(1),'GB, files failing a check:',bad);
for(const[c,t]of Object.entries(T))console.log('code',c,'pieces',t.n,'packed GB',(t.p/1e9).toFixed(2),'unpacked GB',(t.u/1e9).toFixed(2),'ratio',(t.u/t.p).toFixed(2),'largest piece MiB',(t.max/1048576).toFixed(2));
if(process.argv[3])fs.writeFileSync(process.argv[3],rows.join('\n')+'\n');
