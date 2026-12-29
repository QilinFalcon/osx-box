#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include <stdlib.h>
static uint8_t bs[1<<29];static uint32_t T[2000];int nt;static char w[9000][24];int n;long tried;
static inline uint32_t add(uint32_t h,const char*s){for(;*s;s++){h+=(uint8_t)*s;h+=h<<10;h^=h>>6;}return h;}
static inline int hit(uint32_t h){h+=h<<3;h^=h>>11;h+=h<<15;tried++;return bs[h>>3]>>(h&7)&1;}
static uint32_t fin(uint32_t h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}
int main(int ac,char**av){FILE*f=fopen("skhash.txt","r");while(fscanf(f,"%x",&T[nt])==1){bs[T[nt]>>3]|=1<<(T[nt]&7);nt++;}
f=fopen(av[1],"r");while(n<9000&&fscanf(f,"%23s",w[n])==1)n++;int top=atoi(av[2]);
const char*pre[]={"","c","fw","g_","s","cg","rage","aud","sm","phys","net","str"};
const char*suf[]={"","manager","mgr","system","::update","::init","interface","s","wrapper","::updateclass","::initclass","store","::process"};
for(int p=0;p<12;p++)for(int i=0;i<n;i++){uint32_t a=add(add(0,pre[p]),w[i]);for(int k=0;k<13;k++)if(hit(add(a,suf[k])))printf("%08x 1 %s%s%s\n",fin(add(a,suf[k])),pre[p],w[i],suf[k]);
 if(p<3)for(int j=0;j<n;j++){uint32_t b=add(a,w[j]);for(int k=0;k<(p==1?5:1);k++)if(hit(add(b,suf[k])))printf("%08x 2 %s%s%s%s\n",fin(add(b,suf[k])),pre[p],w[i],w[j],suf[k]);}
 if(p==1&&i<top)for(int j=0;j<top;j++){uint32_t b=add(a,w[j]);for(int l=0;l<top;l++){uint32_t c=add(b,w[l]);if(hit(c))printf("%08x 3 %s%s_%s_%s\n",fin(c),pre[p],w[i],w[j],w[l]);}}}
fprintf(stderr,"words %d tried %ld chance hits %.1f\n",n,tried,tried*(double)nt/4294967296.0);}
