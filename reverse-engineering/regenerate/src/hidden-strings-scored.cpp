// Finds loops that decode hidden strings (byte + key, key counts down or up) and prints what they decode.
#include <cstdio>
#include <cstdint>
#include <vector>
#include <string>
#include <set>
#include <cstring>
#include <cctype>
using namespace std;static vector<uint8_t> t,r;const uint64_t TV=0x140001000,RV=0x145f41000;
#include <cmath>
static double lg[256];static void train(){for(int i=0;i<256;i++)lg[i]=-2.5;const char*o="etaoinsrlhdcumpfgybwvkxqjz";for(int i=0;i<26;i++){lg[(int)o[i]]=1.8-i*0.07;lg[o[i]-32]=0.5-i*0.02;}for(char c:string(" /_"))lg[(int)c]=0.9;for(char c:string(".:%-"))lg[(int)c]=0;for(char c='0';c<='9';c++)lg[(int)c]=0;}
static double sc(const string&x){double a=0;for(size_t i=0;i<x.size();i++){a+=lg[(uint8_t)x[i]];if(i&&islower(x[i-1])&&isupper(x[i])==0&&!isalnum(x[i])&&!strchr(" /_.:%",x[i]))a-=1;}return x.empty()?-9:a/x.size();}
int main(){train();FILE*f=fopen("g.exe","rb");t.resize(0x5f3f966);r.resize(0x8a0c0c);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x5f3fe00,0);fread(r.data(),1,r.size(),f);
int loops=0,ok=0,fail=0;for(size_t i=300;i+40<t.size();i++){int step=0,reg=0;size_t e=i;if(t[i]==0x40||t[i]==0x41)e=i+1;if(t[e]!=0xfe)continue;uint8_t m=t[e+1];if((m&0xf8)==0xc8)step=-1;else if((m&0xf8)==0xc0)step=1;else continue;reg=(m&7)|(t[i]==0x41?8:0);if(e==i&&(t[i-1]==0x40||t[i-1]==0x41))continue;
 // the end of the loop: cmp reg64, imm8/imm32; jne back
 int len=0;size_t j;for(j=e+2;j<e+26;j++){if((t[j]==0x48||t[j]==0x49)&&t[j+1]==0x83&&(t[j+2]&0xf8)==0xf8&&t[j+4]==0x75&&t[j+5]>=0x80){len=t[j+3];int back=(int8_t)t[j+5];if(j+6+back>i)len=0;break;}
  if((t[j]==0x48||t[j]==0x49)&&t[j+1]==0x81&&(t[j+2]&0xf8)==0xf8&&t[j+7]==0x75&&t[j+8]>=0x80){len=*(uint32_t*)&t[j+3];break;}}
 if(len<4||len>400)continue;loops++;
 // key: mov reg8, imm8 before the loop
 vector<int> keys;for(size_t k=i-1;k>i-170;k--){if(reg<8&&(t[k]&0xf8)==0xb0&&(t[k]&7)==reg&&t[k-1]!=0x41)keys.push_back(t[k+1]);if(reg>=8&&t[k]==0x41&&(t[k+1]&0xf8)==0xb0&&(t[k+1]&7)==reg-8)keys.push_back(t[k+2]);if((t[k]&0xf8)==0xb8&&(t[k]&7)==(reg&7)&&t[k+2]==0&&t[k+3]==0&&t[k+4]==0)keys.push_back(t[k+1]);if(keys.size()>=3)break;}
 // candidates: rip relative addresses in .rdata
 string best;int bl=0;double bs=-9;for(size_t k=i-260;k<i;k++){int64_t va=TV+k+4+*(int32_t*)&t[k];if(va<(int64_t)RV||va>=(int64_t)(RV+r.size()-len))continue;if((t[k-1]&0xc7)!=5)continue;for(int d=-64;d<=0;d++){if(d&&d>-1)continue;size_t o=va-RV+d;if((int64_t)o<0)continue;if(d&&d%1)continue;if(d!=0)continue;for(int K=0;K<256;K++){string s;for(int q=0;q<len;q++){uint8_t c=r[o+q]+K+step*q;if(c==0&&q>=len-1)break;if(c<32||c>126)break;s+=c;}if((int)s.size()>=min(len-1,14)&&sc(s)>bs){bs=sc(s);bl=s.size();best=s;}}}}
  {/* stores of immediates to the stack */ int M[2][4096];for(auto&a:M)for(int&x:a)x=-1;auto put=[&](int b,int d,uint64_t v,int n){for(int q=0;q<n;q++)if(d+q+2048>=0&&d+q+2048<4096)M[b][d+q+2048]=(v>>(8*q))&255;};uint64_t reg64[8]={};bool has[8]={};for(size_t k=i-300;k<i;k++){const uint8_t*c=&t[k];if(c[0]==0x48&&(c[1]&0xf8)==0xb8){reg64[c[1]&7]=*(uint64_t*)(c+2);has[c[1]&7]=1;}if(c[0]==0xc7&&c[1]==0x44&&c[2]==0x24)put(0,(int8_t)c[3],*(uint32_t*)(c+4),4);if(c[0]==0xc7&&c[1]==0x45)put(1,(int8_t)c[2],*(uint32_t*)(c+3),4);if(c[0]==0xc7&&c[1]==0x84&&c[2]==0x24)put(0,*(int*)(c+3),*(uint32_t*)(c+7),4);if(c[0]==0xc7&&c[1]==0x85)put(1,*(int*)(c+2),*(uint32_t*)(c+6),4);if(c[0]==0x66&&c[1]==0xc7&&c[2]==0x44&&c[3]==0x24)put(0,(int8_t)c[4],*(uint16_t*)(c+5),2);if(c[0]==0x66&&c[1]==0xc7&&c[2]==0x45)put(1,(int8_t)c[3],*(uint16_t*)(c+4),2);if(c[0]==0xc6&&c[1]==0x44&&c[2]==0x24)put(0,(int8_t)c[3],c[4],1);if(c[0]==0xc6&&c[1]==0x45)put(1,(int8_t)c[2],c[3],1);if(c[0]==0x48&&c[1]==0x89&&(c[2]&0xc7)==0x44&&c[3]==0x24&&has[(c[2]>>3)&7])put(0,(int8_t)c[4],reg64[(c[2]>>3)&7],8);if(c[0]==0x48&&c[1]==0x89&&(c[2]&0xc7)==0x45&&has[(c[2]>>3)&7])put(1,(int8_t)c[3],reg64[(c[2]>>3)&7],8);}for(auto&a:M)for(int s=0;s+len<4096;s++)if(a[s]>=0)for(int K=0;K<256;K++){string x;for(int q=0;q<len;q++){if(a[s+q]<0)break;uint8_t c=a[s+q]+K+step*q;if(c<32||c>126)break;x+=c;}if((int)x.size()>=min(len-1,14)&&sc(x)>bs){bs=sc(x);bl=x.size();best=x;}}}
 if(bs>0.6){ok++;printf("%llx\t%d\t%.2f\t%s\n",(unsigned long long)(TV+i),len,bs,best.c_str());}else fail++;}
fprintf(stderr,"loops %d decoded %d not %d\n",loops,ok,fail);}
