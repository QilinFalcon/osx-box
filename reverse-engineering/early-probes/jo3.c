#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include <ctype.h>
static uint32_t T[]={0x0aaf0c57,0x4dae2c6c,0x08ee0c0f,0xec9fe6d3,0xe2a9721d,0x94ec3de8,0xe191d9f7,0x6ca5d587,0xf235b049,0xcdcf5f59,0xc2236321,0xcbdef60f,0xee295129,0xe293d4e0,0x25ab0b59,0x9c05fa82};
static char w[4000][32];int n;static const char*sep[]={""," ","_","-"};
static inline uint32_t add(uint32_t h,const char*s){for(;*s;s++){h+=(uint8_t)tolower(*s);h+=h<<10;h^=h>>6;}return h;}
static inline uint32_t fin(uint32_t h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}
static void chk(uint32_t h,const char*a,const char*s1,const char*b,const char*s2,const char*c,const char*s3,const char*d){h=fin(h);for(int i=0;i<16;i++)if(T[i]==h)printf("%08x %s%s%s%s%s%s%s\n",h,a,s1,b,s2,c,s3,d);}
int main(int ac,char**av){FILE*f=fopen(av[1],"r");while(n<4000&&fscanf(f,"%31s",w[n])==1)n++;long tried=0;
static const char*suf[]={"thread","worker","workerthread","","task","manager","system"};
for(int i=0;i<n;i++){uint32_t a=add(0,w[i]);for(int j=-1;j<n;j++){uint32_t b=j<0?a:add(a,w[j]);for(int l=-1;l<n;l++){if(j<0&&l>=0)continue;uint32_t c=l<0?b:add(b,w[l]);for(int k=0;k<7;k++){if(l>=0&&k>2)continue;tried++;chk(add(c,suf[k]),w[i],"",j<0?"":w[j],"",l<0?"":w[l],"",suf[k]);}}}}
printf("tried %ld, chance hits expected %.2f\n",tried,tried*16/4294967296.0);}
