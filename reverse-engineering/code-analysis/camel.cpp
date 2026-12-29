// PascalCase joaat cracker. pc <hashes> <vocab: word weight> <maxwords> <budget millions> <prefix,prefix,...>
// Candidates are tried in order of likelihood (sum of word costs); prints cost, words, hash, name and the running false-hit estimate.
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <string>
#include <vector>
#include <thread>
#include <algorithm>
#include <map>
using namespace std;typedef uint32_t u;
static inline u A(u h,const char*s,int n){for(int i=0;i<n;i++){h+=(uint8_t)s[i];h+=h<<10;h^=h>>6;}return h;}static inline u F(u h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}
static vector<u> H;static vector<uint8_t> bf(1<<26);static uint64_t sm[1<<15];static inline bool hit(u x){return (sm[x>>17]>>((x>>11)&63)&1)&&(bf[x>>6]>>((x>>3)&7)&1)&&binary_search(H.begin(),H.end(),x);}
struct Wd{string s;double c;};static vector<Wd> W;struct R{double c;int n;u h;string s;};
int main(int c,char**v){char b[256];FILE*f=fopen(v[1],"r");while(fgets(b,256,f))H.push_back(strtoul(b,0,16));fclose(f);sort(H.begin(),H.end());for(auto x:H){bf[x>>6]|=1<<((x>>3)&7);sm[x>>17]|=1ull<<((x>>11)&63);}
double tot=0;f=fopen(v[2],"r");while(fgets(b,256,f)){char w[200];double n=1;if(sscanf(b,"%199s %lf",w,&n)<1)continue;w[0]=toupper(w[0]);W.push_back({w,n});tot+=n;}fclose(f);for(auto&w:W)w.c=-log(w.c/tot);sort(W.begin(),W.end(),[](const Wd&a,const Wd&b){return a.c<b.c;});
vector<string> L;for(auto&w:W){string q=w.s;q[0]=tolower(q[0]);L.push_back(q);}int mw=atoi(v[3]);double budget=atof(v[4])*1e6;vector<string> P;for(char*p=strtok(v[5],",");p;p=strtok(0,","))P.push_back(!strcmp(p,"-")?"":p);
vector<R> out[10];vector<double> tries;for(int d=1;d<=mw;d++){// choose the cost limit for this depth by a histogram
 vector<double> h0(4000,0);for(auto&w:W)h0[min(3999,(int)(w.c*20))]++;vector<double> h=h0;for(int k=1;k<d;k++){vector<double> g(4000,0);for(int i=0;i<4000;i++)if(h[i])for(int j=0;j+i<4000&&j<400;j++)if(h0[j])g[i+j]+=h[i]*h0[j];h=g;}
 double cum=0,lim=0;for(int i=0;i<4000;i++){cum+=h[i]*P.size();if(cum>budget){break;}lim=(i+1)/20.0;}
 vector<thread> th;vector<double> cnt(10,0);for(int t=0;t<10;t++)th.emplace_back([&,t]{int idx=0;double cl=0;for(auto&p:P){u hp=A(0,p.data(),p.size());for(size_t i=0;i<W.size();i++){if((idx++)%10!=t)continue;if(W[i].c>lim)break;
  auto recUnused=[&](auto&&self,u hh,double cost,int dep,string nm)->void{if(dep==d){cl++;u x=F(hh);if(hit(x))out[t].push_back({cost,d,x,nm});return;}for(auto&w:W){double q=cost+w.c;if(q+(d-dep-1)*W[0].c>lim)break;self(self,A(hh,w.s.data(),w.s.size()),q,dep+1,dep+1==d?nm+"|"+w.s:nm+"|"+w.s);}};
  // inline last level without strings
  if(d==1){cl++;u x=F(A(hp,L[i].data(),L[i].size()));if(hit(x))out[t].push_back({W[i].c,1,x,p+W[i].s});}
  else{vector<int> st;auto go=[&](auto&&self,u hh,double cost,int dep)->void{for(int k=0;k<(int)W.size();k++){double q=cost+W[k].c;if(q+(d-dep-1)*W[0].c>lim)break;u h2=A(hh,W[k].s.data(),W[k].s.size());if(dep+1==d){cl++;u x=F(h2);if(hit(x)){string s=p+W[i].s;for(int z:st)s+="|"+W[z].s;s+="|"+W[k].s;out[t].push_back({q,d,x,s});}}else{st.push_back(k);self(self,h2,q,dep+1);st.pop_back();}}};go(go,A(hp,L[i].data(),L[i].size()),W[i].c,1);}
 }}cnt[t]=cl;});for(auto&x:th)x.join();double n=0;for(double x:cnt)n+=x;fprintf(stderr,"%d words: %.1fM tries, %.0f by chance\n",d,n/1e6,n*H.size()/4294967296.0);}
for(auto&o:out)for(auto&r:o)printf("%.2f\t%d\t%08x\t%s\n",r.c,r.n,r.h,r.s.c_str());}
