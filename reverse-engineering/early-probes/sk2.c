#include <stdio.h>
#include <string.h>
#include <stdint.h>
static uint8_t bs[1<<29];static uint32_t T[2000];int nt;static char w[3000][24];int n;long tried;
static inline uint32_t add(uint32_t h,const char*s){for(;*s;s++){h+=(uint8_t)*s;h+=h<<10;h^=h>>6;}return h;}
static uint32_t fin(uint32_t h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}
int main(int ac,char**av){FILE*f=fopen("skhash.txt","r");while(fscanf(f,"%x",&T[nt])==1){bs[T[nt]>>3]|=1<<(T[nt]&7);nt++;}
f=fopen("cur.txt","r");while(n<3000&&fscanf(f,"%23s",w[n])==1)n++;
const char*pre[]={"c","","fw"};const char*suf[]={"manager","mgr","system","data","datamanager","datamgr","population","info","infomanager","helper","tracker","interface","wrapper","component","metadata","store","debug","director","controller","audio","scripts","pool","pools","update","cache","streaming","handler","s"};
for(int p=0;p<3;p++)for(int i=0;i<n;i++){uint32_t a=add(add(0,pre[p]),w[i]);for(int j=0;j<n;j++){uint32_t b=add(a,w[j]);for(int k=0;k<28;k++){uint32_t h=fin(add(b,suf[k]));tried++;if(bs[h>>3]>>(h&7)&1)printf("%08x 3 %s%s_%s_%s\n",h,pre[p],w[i],w[j],suf[k]);}}
 for(int k=0;k<28;k++){uint32_t h=fin(add(a,suf[k]));if(bs[h>>3]>>(h&7)&1)printf("%08x 1 %s%s_%s\n",h,pre[p],w[i],suf[k]);}}
fprintf(stderr,"%d words tried %ld chance %.1f\n",n,tried,tried*(double)nt/4294967296.0);}
