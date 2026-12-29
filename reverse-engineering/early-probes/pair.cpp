// pair <hashes> <big words> <common words> : big alone, big+common, common+big
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>
#include <thread>
#include <algorithm>
using namespace std;typedef uint32_t u;static inline u A(u h,const string&s){for(uint8_t c:s){h+=c;h+=h<<10;h^=h>>6;}return h;}static inline u F(u h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}
static vector<u> H;static uint64_t sm[1<<15];static bool hit(u x){return (sm[x>>17]>>((x>>11)&63)&1)&&binary_search(H.begin(),H.end(),x);}
static vector<string> rd(const char*n,bool cap){vector<string> r;char b[256];FILE*f=fopen(n,"r");while(fgets(b,256,f)){b[strcspn(b," \t\n")]=0;if(cap)b[0]=toupper(b[0]);r.push_back(b);}fclose(f);return r;}
int main(int c,char**v){for(auto&s:rd(v[1],false))H.push_back(strtoul(s.c_str(),0,16));sort(H.begin(),H.end());for(u x:H)sm[x>>17]|=1ull<<((x>>11)&63);auto B=rd(v[2],true),C=rd(v[3],true);int lim=c>4?atoi(v[4]):600;if(C.size()>lim)C.resize(lim);string pre=c>5?v[5]:"";
vector<string> o[10];vector<thread> th;for(int t=0;t<10;t++)th.emplace_back([&,t]{char z[400];u hp=A(0,pre);vector<u> hc;for(auto&w:C)hc.push_back(A(hp,w));for(size_t i=t;i<B.size();i+=10){u h=A(hp,B[i]);if(hit(F(h))){snprintf(z,400,"5.00\t1\t%08x\t%s%s\n",F(h),pre.c_str(),B[i].c_str());o[t].push_back(z);}for(size_t k=0;k<C.size();k++){u x=F(A(h,C[k]));if(hit(x)){snprintf(z,400,"5.00\t2\t%08x\t%s%s|%s\n",x,pre.c_str(),B[i].c_str(),C[k].c_str());o[t].push_back(z);}x=F(A(hc[k],B[i]));if(hit(x)){snprintf(z,400,"5.00\t2\t%08x\t%s%s|%s\n",x,pre.c_str(),C[k].c_str(),B[i].c_str());o[t].push_back(z);}}}});for(auto&x:th)x.join();for(auto&a:o)for(auto&s:a)fputs(s.c_str(),stdout);}
