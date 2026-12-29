// idle_with.js <book>.frames [seconds]: does the idle time grow with draws, passes, ...? middle values by fifth of the draws, and correlations
const [,,f,s=120]=process.argv;let r=require('fs').readFileSync(f,'utf8').trim().split('\n').slice(1).map(l=>l.split(',').map(Number));const e=r.at(-1)[1];r=r.filter(x=>x[1]>e-s*1000&&x[8]>1000&&x[2]<250);
const mean=(a,i)=>a.reduce((t,x)=>t+x[i],0)/a.length,cor=(i,j)=>{const a=mean(r,i),b=mean(r,j);let n=0,p=0,q=0;for(const x of r){n+=(x[i]-a)*(x[j]-b);p+=(x[i]-a)**2;q+=(x[j]-b)**2}return (n/Math.sqrt(p*q)).toFixed(2)};
const N={2:'gap',3:'gpu',5:'commits',6:'passes',7:'compute',8:'draws',9:'barriers',11:'nothing handed in',12:'not begun',13:'encoded',14:'not started'};
console.log(r.length,'frames; mean:',Object.entries(N).map(([i,n])=>n+' '+mean(r,+i).toFixed(1)).join(', '));
for(const j of [2,3,11])console.log(N[j],'goes with',[3,5,6,7,8,9,11].filter(i=>i!=j).map(i=>N[i]+' '+cor(j,i)).join(', '));
r.sort((a,b)=>a[8]-b[8]);for(let k=0;k<5;k++){const a=r.slice(k*r.length/5|0,(k+1)*r.length/5|0);console.log(`draws ${a[0][8]}-${a.at(-1)[8]}:`,[2,3,11,13,14].map(i=>N[i]+' '+mean(a,i).toFixed(1)).join(', '))}
