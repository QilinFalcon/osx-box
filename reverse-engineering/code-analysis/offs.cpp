// offs <disp,disp,...> : functions that read all these offsets from one register
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <map>
#include <set>
using namespace std;int main(int c,char**v){FILE*f=fopen("g.exe","rb");vector<uint8_t>t(0x5f3f966),p(0x36cbac);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x6e03a00,0);fread(p.data(),1,p.size(),f);vector<int> D;for(char*s=strtok(v[1],",");s;s=strtok(0,","))D.push_back(strtol(s,0,16));int need=c>2?atoi(v[2]):D.size();
for(size_t k=0;k+12<=p.size();k+=12){uint32_t a=*(uint32_t*)&p[k],e=*(uint32_t*)&p[k+4];if(!a||e>0x1000+t.size()||e-a>0x6000)continue;map<int,set<int>> m;for(uint32_t i=a-0x1000+2;i+5<e-0x1000;i++){uint8_t r=t[i];int md=r>>6,rm=r&7;if(rm==4||(md!=1&&md!=2))continue;uint8_t o=t[i-1];if(!(o==0x8b||o==0x8d||o==0x10||o==0x6f||o==0x28||o==0x3b||o==0x2f||o==0x2e||o==0x59||o==0x5f||o==0x5d||o==0xb6||o==0xb7||o==0x89||o==0x11))continue;int d=md==1?(int8_t)t[i+1]:*(int32_t*)&t[i+1];for(int x:D)if(x==d)m[rm].insert(d);}
for(auto&x:m)if((int)x.second.size()>=need){printf("%x size %x reg %d hits %zu\n",0x40000000+a,e-a,x.first,x.second.size());break;}}}
