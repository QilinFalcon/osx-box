// reads f:38,f:64,d:78,... <min> : functions that load these fields from one base register. f = float load, d = integer load. Marks virtual functions.
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <map>
#include <set>
#include <unordered_map>
using namespace std;int main(int c,char**v){FILE*f=fopen("g.exe","rb");vector<uint8_t>t(0x5f3f966),p(0x36cbac),r(0x8a0c0c);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x6e03a00,0);fread(p.data(),1,p.size(),f);fseek(f,0x5f3fe00,0);fread(r.data(),1,r.size(),f);unordered_map<uint64_t,uint64_t> vt;for(size_t i=0;i+8<=r.size();i+=8){uint64_t q=*(uint64_t*)&r[i];if(q>=0x140001000&&q<0x145f41000)vt.emplace(q,0x145f41000+i);}
map<int,char> D;for(char*s=strtok(v[1],",");s;s=strtok(0,","))D[strtol(s+2,0,16)]=s[0];int need=atoi(v[2]);
for(size_t k=0;k+12<=p.size();k+=12){uint32_t a=*(uint32_t*)&p[k],e=*(uint32_t*)&p[k+4];if(!a||e>0x1000+t.size()||e-a>0x8000)continue;map<int,set<int>> m;for(uint32_t i=a-0x1000+3;i+5<e-0x1000;i++){int md=t[i]>>6,rm=t[i]&7;if(rm==4||(md!=1&&md!=2))continue;int d=md==1?(int8_t)t[i+1]:*(int32_t*)&t[i+1];auto it=D.find(d);if(it==D.end())continue;uint8_t o=t[i-1],q=t[i-2];bool fl=(o==0x10||o==0x59||o==0x58||o==0x5f||o==0x5d||o==0x5c)&&((q&0x03)==2||(q&3)==0)&&(t[i-3]==0xc5||t[i-3]==0xc1||t[i-3]==0xc4||t[i-4]==0xc4);bool in=o==0x8b||(q==0x0f&&(o==0xb6||o==0xb7));int B=0;if(t[i-3]==0xc4||t[i-4]==0xc4||(in&&(q&0xf1)==0x41))B=8;if((it->second=='f'&&fl)||(it->second=='d'&&in))m[rm+B].insert(d);}
for(auto&x:m)if((int)x.second.size()>=need){auto w=vt.find(0x140000000ull+a);printf("%llx size %x base %d hits %zu %s\n",0x140000000ull+a,e-a,x.first,x.second.size(),w!=vt.end()?"virtual":"");break;}}}
