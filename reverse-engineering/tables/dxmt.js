// dxmt.js <gpu-instructions.tsv>: what DXMT's AIRBuilder (f9bff57) has for each instruction the game uses
const L=require('fs').readFileSync(process.argv[2],'utf8').trim().split('\n').slice(1).map(l=>l.split('\t')).filter(r=>r[0]=='instruction');
const R=[
['4 missing: no building block',/bvh|swappc|setpc|getpc|_f64|bpermute|s_sleep|s_setreg_b32$/],
['0 falls away',/waitcnt|_nop$|inst_prefetch|endpgm|setreg_imm32/],
['2 one call of the builder',/^image_(?!atomic)|^image_atomic|^v_(fma|fmac|mad|mac|madak|fmaak)_f|^v_(max|min|sqrt|rsq|exp|log|fract|trunc|floor|ceil|rndne)_f|^v_(max|min)_[iu]|^s_(max|min)_|mul_hi|s_brev|bfrev|s_bcnt|v_bcnt|ffb|_ff1|flbit|barrier|atomic|readfirstlane|^ds_(add|or|and|max|min|wrxchg|cmpst)|readlane/],
['3 put together from several',/^exp$|cube|med3|max3|min3|legacy|ds_swizzle|permlane|writelane|mbcnt|wqm|saveexec|wrexec|cmpx|interp|format|fma_mix|v_pk_|cmp_class|_sin_|_cos_|v_mad_[iu]|perm_b32|cvt_pk|sendmsg|movrel|setreg|sad|d16|cbranch_exec|add_co|addc|subb|sub_co|subrev_co/],
['1 plain LLVM, no builder needed',/./]];
const o={};let T=0;for(const r of L){const k=R.find(x=>x[1].test(r[2]))[0];(o[k]??={n:new Set,x:0,l:[]});o[k].n.add(r[2]);o[k].x+=+r[7]??0;T+=+r[7];o[k].l.push([r[2],+r[7]])}
for(const k of Object.keys(o).sort()){console.log(`${k}: ${o[k].n.size} instructions, ${(100*o[k].x/T).toFixed(2)} % of places`);console.log('   '+o[k].l.sort((a,b)=>b[1]-a[1]).slice(0,k[0]=='4'?40:200).map(x=>x[0]).join(' ').slice(0,1500))}
