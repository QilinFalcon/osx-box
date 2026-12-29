// functions with: vmovss a(%x),%xmm  ... vmovss %xmm, b(%y)  within 40 bytes
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <vector>
using namespace std;int main(int c,char**v){int A=strtol(v[1],0,16),B=strtol(v[2],0,16),W=c>3?atoi(v[3]):60;FILE*f=fopen("g.exe","rb");vector<uint8_t>t(0x5f3f966);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);auto mem=[&](size_t i,int d,uint8_t op,int&reg){size_t m=0;if(t[i]==0xc5&&(t[i+1]&3)==2&&t[i+2]==op)m=i+3;else if(t[i]==0xc4&&t[i+3]==op)m=i+4;else return false;int md=t[m]>>6,rm=t[m]&7;if(rm==4||(md!=1&&md!=2))return false;int x=md==1?(int8_t)t[m+1]:*(int*)&t[m+1];if(x!=d)return false;reg=((t[m]>>3)&7);return true;};int n=0;for(size_t i=0;i+W+12<t.size();i++){int r,q;if(!mem(i,A,0x10,r))continue;for(size_t k=i+4;k<i+W;k++)if(mem(k,B,0x11,q)&&q==r){printf("%llx\n",0x140001000ull+i);n++;break;}}fprintf(stderr,"%d\n",n);}
