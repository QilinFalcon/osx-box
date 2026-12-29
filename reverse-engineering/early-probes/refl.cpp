#include <cstdio>
#include <cstdint>
#include <vector>
#include <map>
#include <string>
using namespace std;
int main(){FILE*f=fopen("g.exe","rb");vector<uint8_t>d(0x622e00);fseek(f,0x67e0c00,0);fread(d.data(),1,d.size(),f);const uint64_t V=0x1467e2000,E=V+d.size();
auto u32=[&](uint64_t a){return *(uint32_t*)&d[a-V];};auto u16=[&](uint64_t a){return *(uint16_t*)&d[a-V];};auto u64=[&](uint64_t a){return *(uint64_t*)&d[a-V];};
FILE*o=fopen("structs.tsv","w");int n=0,mem=0,empty=0;map<int,int> types,bad;
for(uint64_t S=V+0x10;S+64<E;S++){uint64_t P=u64(S-8);if(P<V||P+64>E)continue;if(u64(S-16)!=0)continue;uint32_t h=u32(S),sz=u32(S+4);if(!h||!sz||sz>0x40000)continue;if(P>=S||S-P>0x20000){bad[0]++;continue;}
 int c=u16(P+1);if(c<1||c>600||P+3+2*c>E){bad[1]++;continue;}bool ok=true;uint32_t prev=0;vector<string> lines;
 for(int i=0;i<c&&ok;i++){uint32_t off=u32(S+10+4*i);uint64_t m=P+0x18+u16(P+3+2*i);if(m+16>E||off>=sz){ok=false;break;}uint8_t ty=d[m+4-V],sub=d[m+5-V];uint32_t mh=u32(m);if(ty>40||!mh){ok=false;break;}char b[160];snprintf(b,160,"\t%x\t%08x\t%d\t%d\t%x\t%llx\n",off,mh,ty,sub,u16(m+6),(unsigned long long)(m-0x18));lines.push_back(b);}
 if(!ok){bad[2]++;continue;}n++;mem+=c;fprintf(o,"S\t%llx\t%08x\t%x\t%d\t%x\n",(unsigned long long)(S-16),h,sz,c,u16(S+8));for(auto&l:lines)fputs(l.c_str(),o);for(int i=0;i<c;i++)types[d[P+0x18+u16(P+3+2*i)+4-V]]++;}
printf("structs %d members %d bad %d/%d/%d\n",n,mem,bad[0],bad[1],bad[2]);for(auto&t:types)printf(" t%d=%d",t.first,t.second);puts("");}
