#include "nam_ir.h"
#include "text.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <limits>
#include <numbers>
#include <stdexcept>

namespace namplivi::effects {
namespace {
struct Complex {float re=0,im=0;};
constexpr uint32_t HeadFrames=256, WorkQuantum=32;
// The conversion kernel spans 32 zero crossings on either side, at the lower of the two rates.
constexpr double KernelCrossings=32;
// The kernel's reach past the last source frame, in target frames: at most 32 frames of the
// slowest source at the fastest target.
constexpr double MaximumKernelTail=KernelCrossings*IrMaximumRate/8000;
struct TierShape {uint32_t block=0,partitions=0,end=0;};
struct Layout {
    uint32_t frames=0,channels=0,kernels=0,largest=0;
    std::array<TierShape,3> tiers{};
    uint64_t bytes=0;
};
enum class JobPhase {Idle,FillForward,Forward,StoreHistory,Multiply,Mirror,ReorderInverse,Inverse,Output};
struct Tier {
    uint32_t block=0,partitions=0,position=0,historyIndex=0,order=0;
    uint32_t channel=0,cursor=0,partition=0,fftStage=1,quota=0,jobUnits=0,remaining=0;
    JobPhase phase=JobPhase::Idle;
    std::unique_ptr<Complex[]> kernel,history,twiddles,work;
    std::unique_ptr<uint32_t[]> reversed;
    std::unique_ptr<float[]> inputs,outputs,overlap;
    // Ownership is fixed above. Only these non-owning bank pointers are swapped.
    float* filling=nullptr;float* jobInput=nullptr;float* ready=nullptr;float* nextReady=nullptr;
    void next(JobPhase value) noexcept {phase=value;cursor=0;}
};
// Its text, a translation, is looked up even when `good` holds: the checks made per coefficient
// throw themselves instead, so that a valid response costs no lookup per sample.
void require(bool good,const std::string& text){if(!good)throw std::invalid_argument(text);}
void cancel(const std::function<void()>& callback){if(callback)callback();}
bool finite(Complex value) noexcept {return std::isfinite(value.re)&&std::isfinite(value.im);}
// Iterative radix-2 FFT. Its only scratch and twiddles belong to this processor;
// no library dispatch, planning, lock, heap operation or lazy setup in process.
void transform(Complex* values,uint32_t count,const Complex* twiddles,bool inverse) noexcept {
    for(uint32_t i=1,j=0;i<count;++i){
        uint32_t bit=count>>1;for(;j&bit;bit>>=1)j^=bit;j^=bit;
        if(i<j)std::swap(values[i],values[j]);
    }
    for(uint32_t length=2;length<=count;length<<=1){
        const uint32_t half=length/2,stride=count/length;
        for(uint32_t start=0;start<count;start+=length)for(uint32_t j=0;j<half;++j){
            const Complex w=twiddles[j*stride],a=values[start+j],b=values[start+j+half];
            const float wi=inverse?-w.im:w.im;
            const Complex product{b.re*w.re-b.im*wi,b.re*wi+b.im*w.re};
            values[start+j]={a.re+product.re,a.im+product.im};
            values[start+j+half]={a.re-product.re,a.im-product.im};
        }
    }
    if(inverse){const float scale=1.f/count;for(uint32_t i=0;i<count;++i){values[i].re*=scale;values[i].im*=scale;}}
}
class IrProcessor final : public ProcessingNode {
    PrepareSpec spec;
    uint32_t kernelChannels=1,headCount=0,headPosition=0;
    bool usesFft=false;
    std::array<std::array<double,HeadFrames>,2> head{},headHistory{};
    std::array<std::array<double,MaxBlockFrames>,2> staged{};
    std::array<Tier,3> tiers;
    // A unit handles ONE element/butterfly/complex MAC, never a whole array.
    // Even zero filling, inverse permutation/scaling, history and overlap writes
    // are quota work. Control transitions and raw pointer swaps have fixed cost.
    bool workSlice(Tier& tier) noexcept {
        const uint32_t b=tier.block,bins=b+1,p=tier.partitions,n=2*b;
        uint32_t allowance=tier.quota;
        while(allowance&&tier.phase!=JobPhase::Idle){
            uint32_t done=0;
            switch(tier.phase){
            case JobPhase::FillForward:
                done=std::min(allowance,n-tier.cursor);
                for(uint32_t i=tier.cursor;i<tier.cursor+done;++i)
                    tier.work[tier.reversed[i]]={i<b?tier.jobInput[tier.channel*b+i]:0,0};
                tier.cursor+=done;
                if(tier.cursor==n){tier.fftStage=1;tier.next(JobPhase::Forward);}
                break;
            case JobPhase::Forward:
            case JobPhase::Inverse: {
                const bool inverse=tier.phase==JobPhase::Inverse;
                done=std::min(allowance,b-tier.cursor);
                const uint32_t half=1u<<(tier.fftStage-1),strideShift=tier.order-tier.fftStage;
                for(uint32_t k=tier.cursor;k<tier.cursor+done;++k){
                    const uint32_t j=k&(half-1),index=((k>>(tier.fftStage-1))<<tier.fftStage)+j;
                    const Complex w=tier.twiddles[j<<strideShift],a=tier.work[index],other=tier.work[index+half];
                    const float wi=inverse?-w.im:w.im;
                    const Complex product{other.re*w.re-other.im*wi,other.re*wi+other.im*w.re};
                    tier.work[index]={a.re+product.re,a.im+product.im};
                    tier.work[index+half]={a.re-product.re,a.im-product.im};
                }
                tier.cursor+=done;
                if(tier.cursor==b){tier.cursor=0;if(++tier.fftStage>tier.order)tier.next(inverse?JobPhase::Output:JobPhase::StoreHistory);}
                break;
            }
            case JobPhase::StoreHistory: {
                done=std::min(allowance,bins-tier.cursor);
                Complex* destination=tier.history.get()+(size_t(tier.channel)*p+tier.historyIndex)*bins;
                for(uint32_t bin=tier.cursor;bin<tier.cursor+done;++bin){
                    if(!finite(tier.work[bin]))return false;
                    destination[bin]=tier.work[bin];tier.work[bin]={};
                }
                tier.cursor+=done;
                if(tier.cursor==bins){tier.partition=0;tier.next(JobPhase::Multiply);}
                break;
            }
            case JobPhase::Multiply: {
                done=std::min(allowance,bins-tier.cursor);
                const uint32_t kernelChannel=kernelChannels==1?0:tier.channel;
                const Complex* h=tier.kernel.get()+(size_t(kernelChannel)*p+tier.partition)*bins;
                const uint32_t past=(tier.historyIndex+p-tier.partition)%p;
                const Complex* x=tier.history.get()+(size_t(tier.channel)*p+past)*bins;
                for(uint32_t bin=tier.cursor;bin<tier.cursor+done;++bin){
                    tier.work[bin].re+=h[bin].re*x[bin].re-h[bin].im*x[bin].im;
                    tier.work[bin].im+=h[bin].re*x[bin].im+h[bin].im*x[bin].re;
                }
                tier.cursor+=done;
                if(tier.cursor==bins){tier.cursor=0;if(++tier.partition==p)tier.next(JobPhase::Mirror);}
                break;
            }
            case JobPhase::Mirror:
                done=std::min(allowance,b-1-tier.cursor);
                for(uint32_t k=tier.cursor;k<tier.cursor+done;++k){const uint32_t bin=k+1;tier.work[n-bin]={tier.work[bin].re,-tier.work[bin].im};}
                tier.cursor+=done;if(tier.cursor==b-1)tier.next(JobPhase::ReorderInverse);
                break;
            case JobPhase::ReorderInverse:
                done=std::min(allowance,n-1-tier.cursor);
                for(uint32_t k=tier.cursor;k<tier.cursor+done;++k){const uint32_t index=k+1,reversed=tier.reversed[index];if(index<reversed)std::swap(tier.work[index],tier.work[reversed]);}
                tier.cursor+=done;if(tier.cursor==n-1){tier.fftStage=1;tier.next(JobPhase::Inverse);}
                break;
            case JobPhase::Output: {
                done=std::min(allowance,b-tier.cursor);const float scale=1.f/n;
                for(uint32_t i=tier.cursor;i<tier.cursor+done;++i){
                    const uint32_t offset=tier.channel*b+i;
                    const float value=tier.work[i].re*scale+tier.overlap[offset],tail=tier.work[b+i].re*scale;
                    if(!std::isfinite(value)||!std::isfinite(tail))return false;
                    tier.nextReady[offset]=value;tier.overlap[offset]=tail;
                }
                tier.cursor+=done;
                if(tier.cursor==b){
                    if(++tier.channel==spec.channels){tier.next(JobPhase::Idle);tier.historyIndex=(tier.historyIndex+1)%p;}
                    else tier.next(JobPhase::FillForward);
                }
                break;
            }
            case JobPhase::Idle:break;
            }
            if(done==0||done>tier.remaining)return false;
            allowance-=done;tier.remaining-=done;
        }
        return tier.phase==JobPhase::Idle?tier.remaining==0:tier.remaining>0;
    }
public:
    IrProcessor(PrepareSpec prepared,const Layout& layout,const float* coefficients,const std::function<void()>& checkCancelled)
        :spec(prepared),kernelChannels(layout.kernels),headCount(std::min(layout.frames,HeadFrames)),usesFft(layout.largest!=0) {
        for(uint32_t c=0;c<kernelChannels;++c)for(uint32_t i=0;i<headCount;++i)head[c][i]=coefficients[size_t(c)*layout.frames+i];
        for(size_t index=0;index<tiers.size();++index){
            const auto shape=layout.tiers[index];if(!shape.partitions)continue;
            cancel(checkCancelled);auto& tier=tiers[index];const uint32_t b=shape.block,p=shape.partitions,bins=b+1,n=2*b;
            tier.block=b;tier.partitions=p;
            for(uint32_t size=n;size>1;size>>=1)++tier.order;
            // Per channel: fill N, FFT B*order, history/store/clear bins,
            // MAC P*bins, mirror B-1, reverse N-1, inverse B*order, output B.
            // Each output unit includes both inverse scales and overlap writes.
            tier.jobUnits=spec.channels*(n+2*b*tier.order+bins+p*bins+(b-1)+(n-1)+b);
            const uint32_t slices=b/WorkQuantum;tier.quota=(tier.jobUnits+slices-1)/slices;
            tier.kernel=std::make_unique<Complex[]>(size_t(kernelChannels)*p*bins);
            tier.history=std::make_unique<Complex[]>(size_t(spec.channels)*p*bins);
            tier.twiddles=std::make_unique<Complex[]>(b);
            tier.work=std::make_unique<Complex[]>(n);
            tier.reversed=std::make_unique<uint32_t[]>(n);
            tier.inputs=std::make_unique<float[]>(size_t(spec.channels)*b*2);
            tier.outputs=std::make_unique<float[]>(size_t(spec.channels)*b*2);
            tier.overlap=std::make_unique<float[]>(size_t(spec.channels)*b);
            tier.filling=tier.inputs.get();tier.jobInput=tier.filling+spec.channels*b;
            tier.ready=tier.outputs.get();tier.nextReady=tier.ready+spec.channels*b;
            for(uint32_t i=0;i<n;++i){uint32_t bits=i,reversed=0;for(uint32_t bit=0;bit<tier.order;++bit){reversed=(reversed<<1)|(bits&1);bits>>=1;}tier.reversed[i]=reversed;}
            for(uint32_t i=0;i<b;++i){const double angle=-std::numbers::pi*i/b;tier.twiddles[i]={static_cast<float>(std::cos(angle)),static_cast<float>(std::sin(angle))};}
            for(uint32_t c=0;c<kernelChannels;++c)for(uint32_t partition=0;partition<p;++partition){
                cancel(checkCancelled);std::fill_n(tier.work.get(),n,Complex{});
                for(uint32_t i=0;i<b;++i){const uint32_t offset=2*b+partition*b+i;if(offset<shape.end)tier.work[i].re=coefficients[size_t(c)*layout.frames+offset];}
                transform(tier.work.get(),n,tier.twiddles.get(),false);
                for(uint32_t i=0;i<bins;++i)if(!finite(tier.work[i]))throw std::invalid_argument(npl::tr("IR coefficients outside the convolution's numeric range."));
                std::copy_n(tier.work.get(),bins,tier.kernel.get()+(size_t(c)*p+partition)*bins);
            }
        }
        cancel(checkCancelled);
    }
    bool process(const ProcessBlock& block,const NodeParameters&) noexcept override {
        if(block.channels!=spec.channels||block.frames>spec.maxBlockFrames||!block.input||!block.output)return false;
        for(uint32_t c=0;c<block.channels;++c){
            if(!block.input[c]||!block.output[c])return false;
            for(uint32_t i=0;i<block.frames;++i){const double value=block.input[c][i];if(!std::isfinite(value)||(usesFft&&std::abs(value)>std::numeric_limits<float>::max()))return false;}
        }
        for(uint32_t frame=0;frame<block.frames;++frame){
            for(uint32_t c=0;c<block.channels;++c){
                const double input=block.input[c][frame];headHistory[c][headPosition]=input;
                const auto& h=head[kernelChannels==1?0:c];double value=0;
                for(uint32_t tap=0;tap<headCount;++tap)value+=h[tap]*headHistory[c][(headPosition+HeadFrames-tap)&(HeadFrames-1)];
                for(auto& tier:tiers)if(tier.partitions){
                    value+=tier.ready[c*tier.block+tier.position];
                    tier.filling[c*tier.block+tier.position]=static_cast<float>(input);
                }
                if(!std::isfinite(value))return false;staged[c][frame]=value;
            }
            headPosition=(headPosition+1)&(HeadFrames-1);
            for(auto& tier:tiers)if(tier.partitions){
                ++tier.position;
                if(tier.phase!=JobPhase::Idle&&tier.position%WorkQuantum==0&&!workSlice(tier))return false;
                if(tier.position==tier.block){
                    // Every operation for both channels must finish before the
                    // result becomes due at 2B. No emergency full-job fallback.
                    if(tier.phase!=JobPhase::Idle||tier.remaining!=0)return false;
                    std::swap(tier.ready,tier.nextReady);std::swap(tier.filling,tier.jobInput);
                    tier.position=0;tier.channel=0;tier.remaining=tier.jobUnits;tier.next(JobPhase::FillForward);
                }
            }
        }
        for(uint32_t c=0;c<block.channels;++c)std::copy_n(staged[c].data(),block.frames,block.output[c]);
        return true;
    }
};
Layout checkedLayout(const PrepareSpec& spec,const ImpulseResponseData& source){
    require(std::isfinite(spec.sampleRate)&&spec.sampleRate>=8000&&spec.sampleRate<=192000&&spec.maxBlockFrames>=32
        &&spec.maxBlockFrames<=MaxBlockFrames&&spec.channels>=1&&spec.channels<=2,npl::tr("Invalid IR preparation."));
    require(source.sampleRate>=8000&&source.sampleRate<=192000&&source.channels>=1&&source.channels<=spec.channels
        &&irFramesAdmitted(source.frames,source.sampleRate),npl::tr("IR source out of range."));
    for(uint32_t c=0;c<source.channels;++c)if(source.samples[c].size()!=source.frames)throw std::invalid_argument(npl::tr("Inconsistent IR coefficient size."));
    Layout result;result.channels=spec.channels;result.kernels=source.channels;
    // A converted response keeps the kernel's ringing after its last source frame: cut at the
    // source's duration, a response whose sound ends at its last frame would lose part of it.
    const double ratio=double(source.sampleRate)/spec.sampleRate,radius=KernelCrossings/std::min(1.,1/ratio);
    double frames=std::ceil(double(source.frames)/ratio);
    if(source.sampleRate!=spec.sampleRate)frames=std::max(frames,std::ceil((double(source.frames)-1+radius)/ratio));
    require(frames>=1&&frames<=double(IrMaximumSeconds)*IrMaximumRate+MaximumKernelTail,npl::tr("Converted IR out of range."));result.frames=static_cast<uint32_t>(frames);
    const std::array<uint32_t,3> blocks{128,1024,8192},ends{2048,16384,result.frames};
    // All dimensions have been bounded above before multiplication. This is the
    // maximum simultaneously requested heap payload, including conversion and
    // all fixed processor members. No source data is counted twice: the caller
    // owns it.
    result.bytes=sizeof(IrProcessor)+uint64_t(result.frames)*result.kernels*sizeof(float);
    for(size_t i=0;i<blocks.size();++i){
        const uint32_t b=blocks[i],end=std::min(result.frames,ends[i]);
        if(end<=2*b)continue;
        const uint32_t partitions=(end-2*b+b-1)/b;result.tiers[i]={b,partitions,end};result.largest=b;
        result.bytes+=uint64_t(result.kernels+result.channels)*partitions*(b+1)*sizeof(Complex);
        result.bytes+=uint64_t(b)*3*sizeof(Complex)+uint64_t(2*b)*sizeof(uint32_t)+uint64_t(result.channels)*b*5*sizeof(float);
    }
    // Reserve a further 64 KiB for bounded control stack/allocator bookkeeping;
    // process working buffers themselves are already included exactly above.
    require(result.bytes<=IrDspMemoryBytes-65536,npl::tr("IR preparation memory over budget."));
    return result;
}
std::unique_ptr<float[]> convert(const PrepareSpec& spec,const ImpulseResponseData& source,const Layout& layout,const std::function<void()>& checkCancelled){
    auto result=std::make_unique<float[]>(size_t(layout.frames)*source.channels);
    const double ratio=double(source.sampleRate)/spec.sampleRate;
    if(source.sampleRate==spec.sampleRate){
        for(uint32_t at=0;at<source.frames;at+=256){cancel(checkCancelled);const uint32_t count=std::min(256u,source.frames-at);
            for(uint32_t c=0;c<source.channels;++c)std::copy_n(source.samples[c].data()+at,count,result.get()+size_t(c)*layout.frames+at);}
        return result;
    }
    // r=source/target, c=min(1,1/r), z=c*(m*r-i).
    // h'[m]=r*sum_i h[i]*c*sinc(z)*(.42+.5*cos(pi*z/32)+.08*cos(2*pi*z/32)), |z|<32.
    // Zero extension, no content-dependent normalisation. At 192 -> 8 kHz:
    // c=1/24, radius=768 source samples (1536-wide support, endpoints zero).
    const double cutoff=std::min(1.,1/ratio),radius=KernelCrossings/cutoff,pi=std::numbers::pi;
    for(uint32_t m=0;m<layout.frames;++m){
        if(m%256==0)cancel(checkCancelled);const double time=m*ratio;
        const int64_t first=std::max<int64_t>(0,static_cast<int64_t>(std::ceil(time-radius)));
        const int64_t last=std::min<int64_t>(source.frames-1,static_cast<int64_t>(std::floor(time+radius)));
        std::array<double,2> sum{};
        for(int64_t i=first;i<=last;++i){
            if(source.samples[0][i]==0&&(source.channels==1||source.samples[1][i]==0))continue;
            const double z=cutoff*(time-i);if(std::abs(z)>=32)continue;
            const double sinc=z==0?1:std::sin(pi*z)/(pi*z);
            const double weight=cutoff*sinc*(.42+.5*std::cos(pi*z/32)+.08*std::cos(2*pi*z/32));
            for(uint32_t c=0;c<source.channels;++c)sum[c]+=source.samples[c][i]*weight;
        }
        for(uint32_t c=0;c<source.channels;++c){const double value=ratio*sum[c];
            if(!(std::isfinite(value)&&std::abs(value)<=std::numeric_limits<float>::max()))throw std::invalid_argument(npl::tr("IR conversion outside the numeric range."));
            result[size_t(c)*layout.frames+m]=static_cast<float>(value);}
    }
    return result;
}
}
std::unique_ptr<ProcessingNode> createNamIr(const PrepareSpec& spec,const ImpulseResponseData& source,const std::function<void()>& checkCancelled){
    cancel(checkCancelled);const auto layout=checkedLayout(spec,source);
    // Validate caller-provided finite samples and cancellation before DSP allocation.
    for(uint32_t i=0;i<source.frames;++i){if(i%4096==0)cancel(checkCancelled);for(uint32_t c=0;c<source.channels;++c)
        if(!std::isfinite(source.samples[c][i]))throw std::invalid_argument(npl::tr("IR coefficient not finite."));}
    auto coefficients=convert(spec,source,layout,checkCancelled);
    auto result=std::make_unique<IrProcessor>(spec,layout,coefficients.get(),checkCancelled);
    cancel(checkCancelled);return result;
}
}
