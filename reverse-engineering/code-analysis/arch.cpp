// After "mov R,[X+0x20]" (object -> definition), which offsets of R are read within the next 48 bytes, split by float / integer / write.
#include <cstdio>
#include <cstdint>
#include <vector>
#include <map>
#include <algorithm>
using namespace std;typedef uint64_t U;int main(){FILE*f=fopen("g.exe","rb");vector<uint8_t>t(0x5f3f966);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);map<int,vector<U>> fl,in,wr;for(size_t i=0;i+70<t.size();i++){if((t[i]&0xf8)!=0x48||t[i+1]!=0x8b||(t[i+2]>>6)!=1||(t[i+2]&7)==4||t[i+3]!=0x20)continue;int R=((t[i+2]>>3)&7)|((t[i]&4)?8:0);for(size_t k=i+4;k<i+52;k++){if(t[k]==0xe8||t[k]==0xc3)break;int md=t[k]>>6,rm=t[k]&7;if((md!=1&&md!=2)||rm==4||rm!=(R&7))continue;bool vex=t[k-3]==0xc5||t[k-4]==0xc5;int d=md==1?(int8_t)t[k+1]:*(int*)&t[k+1];if(d<0||d>0x200)continue;uint8_t o=t[k-1],q=t[k-2];
 if(vex&&(q&3)==2&&(o==0x10||o==0x59||o==0x58||o==0x5c||o==0x5d||o==0x5f))fl[d].push_back(0x140001000+k-3);else if(vex&&o==0x11&&(q&3)==2)wr[d].push_back(0x140001000+k-3);else if(!vex&&o==0x8b&&(q&0xf0)!=0x40)in[d].push_back(0x140001000+k-1);}}
for(auto P:{make_pair("float reads",&fl),make_pair("float writes",&wr)}){vector<pair<int,int>> v;for(auto&x:*P.second)v.push_back({x.second.size(),x.first});sort(v.rbegin(),v.rend());printf("%s:",P.first);for(int i=0;i<14&&i<v.size();i++)printf(" +%x:%d",v[i].second,v[i].first);puts("");}
for(int d:{0x60,0x64,0x68,0x6c,0x70,0x74,0x78,0x3c,0x58,0x5c})if(fl.count(d)){printf("+%x at",d);for(int i=0;i<10&&i<fl[d].size();i++)printf(" %llx",fl[d][i]);puts("");}}
