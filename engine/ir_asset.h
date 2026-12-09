#pragma once
#include <algorithm>
#include <array>
#include "text.h"
#include <bit>
#include <cmath>
#include <cstdint>
#include <memory>
#include <numbers>
#include <span>
#include <stdexcept>
#include <vector>

namespace namplivi {
// The longest impulse response, at its own rate, once its final silence is cut; the core's WAV rules
// hold the same limits and cut at the same frame.
inline constexpr uint32_t IrMaximumSeconds=20,IrMaximumRate=192000;
inline bool irFramesAdmitted(uint64_t frames,uint64_t rate) noexcept {return frames>=1 && frames<=uint64_t(IrMaximumSeconds)*rate;}
// A response ends at its last frame where a channel's magnitude exceeds this share of the file's
// peak, -90 dB, both compared as doubles of the decoded floats.
inline constexpr double IrSilenceRatio=3.1622776601683795e-5;
// The longest IR at the highest rate, stereo, 32-bit, holds 30.72 MB of samples.
inline constexpr uint64_t IrMaximumFileBytes=32ULL*1024*1024;
// A plan holds this many IRs; the IRs in flight, its own and a retiring plan's, twice as many.
inline constexpr uint64_t IrMaximumPlanCount=8;
inline constexpr uint64_t IrMaximumPlanFileBytes=IrMaximumPlanCount*IrMaximumFileBytes;
// Holds the convolution of the longest stereo IR at the chain's 48 kHz, with its partitions,
// histories and converted kernels. createNamIr bounds its preparation by this.
inline constexpr uint64_t IrDspMemoryBytes=80ULL*1024*1024;
// Includes the file and its decoded samples (each at most IrMaximumFileBytes: only the frames
// before the cut are decoded, at most the longest IR), conversion scratch, FFT partitions and histories.
inline constexpr uint64_t IrInstanceMemoryBytes=IrDspMemoryBytes+2*IrMaximumFileBytes;
inline constexpr uint64_t IrMaximumPlanMemoryBytes=IrMaximumPlanCount*IrInstanceMemoryBytes,
    IrMaximumLiveMemoryBytes=2*IrMaximumPlanMemoryBytes;
struct IrMemoryBudget { uint64_t used=0; }; // control thread only
class IrMemoryLease {
    std::shared_ptr<IrMemoryBudget> budget;
public:
    explicit IrMemoryLease(std::shared_ptr<IrMemoryBudget> shared):budget(std::move(shared)) {
        if(budget->used>IrMaximumLiveMemoryBytes-IrInstanceMemoryBytes)throw std::invalid_argument(npl::tr("IR memory of the plans in flight over budget."));
        budget->used+=IrInstanceMemoryBytes;
    }
    ~IrMemoryLease() {budget->used-=IrInstanceMemoryBytes;}
    IrMemoryLease(const IrMemoryLease&)=delete;
    IrMemoryLease& operator=(const IrMemoryLease&)=delete;
};
struct ImpulseResponseData {
    uint32_t sampleRate=0,channels=0,frames=0;
    std::array<std::vector<float>,2> samples;
};
// Cabinet IR files are normalised to their peak, so played as they are they add 11 to 17 dB to an
// amplifier without a cabinet. A fixed -18 dB, the NAM plugin's law, keeps the level closest to the
// amplifier's: measured, it lands 1 to 7 dB below it, where the TONE3000 plugin's unit-energy law
// lands 7 to 12 dB below. The convolution keeps the file's magnitude response at any rate, so the
// gain does not depend on the file's rate.
inline constexpr float CabinetIrGain=0.125892541f; // 10^(-18/20)
// A room's or a reverb's response is levelled by its energy in the guitar's band instead: a file's
// peak says nothing of how loud its tail sounds, and its raw energy lies outside the band a guitar
// excites by a different share for each file. A first-order high-pass and a second-order
// Butterworth low-pass weight the energy like the spectrum of a guitar behind an amplifier: fitted
// on two trained amplifier models together, one with its energy in the middle, one in the bass with
// harmonics far above.
inline constexpr double GuitarBandLowHz=80,GuitarBandHighHz=600;
// The convolution keeps the file's magnitude response at the chain's rate, so a file at twice the
// rate holds half the energy per sample for the same sound: the energy is counted at this rate.
inline constexpr double RoomIrReferenceRate=48000;
// The guitar-band energy that makes a guitar behind an amplifier come out of the response, at full
// mix, as loud as out of the Reverb block at full mix and its other defaults; measured against the
// block behind the two amplifiers the band is fitted on.
inline constexpr double RoomIrReferenceEnergy=.0298;
// How long the band filters keep ringing after the file's end, counted in its energy.
inline constexpr double GuitarBandRingSeconds=.1;
// The largest gain a room's response gets: a response nearly silent, or sounding above the guitar's
// band, holds next to no energy in the band and would otherwise be raised without bound.
inline constexpr float RoomIrMaximumGain=31.6227766f; // 10^(30/20)
// Guitar-band energy, at the reference rate, averaged over the channels: a mono file plays on both
// sides as one channel of a stereo file plays on its own.
inline double guitarBandEnergy(const ImpulseResponseData& response) noexcept {
    struct Biquad {
        double b0=0,b1=0,b2=0,a1=0,a2=0,x1=0,x2=0,y1=0,y2=0;
        double next(double x) noexcept {const double y=b0*x+b1*x1+b2*x2-a1*y1-a2*y2;x2=x1;x1=x;y2=y1;y1=y;return y;}
    };
    const auto highPass=[](double hertz,double rate) {
        const double k=std::tan(std::numbers::pi*hertz/rate);Biquad f;
        f.b0=1/(1+k);f.b1=-f.b0;f.a1=(k-1)/(k+1);return f;
    };
    const auto lowPass=[](double hertz,double rate) {
        const double w=2*std::numbers::pi*hertz/rate,c=std::cos(w),alpha=std::sin(w)/std::sqrt(2.0),a0=1+alpha;Biquad f;
        f.b0=(1-c)/2/a0;f.b1=(1-c)/a0;f.b2=f.b0;f.a1=-2*c/a0;f.a2=(1-alpha)/a0;return f;
    };
    const double rate=response.sampleRate;const auto ringing=static_cast<uint64_t>(GuitarBandRingSeconds*response.sampleRate);
    double energy=0;
    for(uint32_t channel=0;channel<response.channels;++channel) {
        auto low=highPass(GuitarBandLowHz,rate),high=lowPass(GuitarBandHighHz,rate);
        for(uint64_t frame=0;frame<uint64_t(response.frames)+ringing;++frame) {
            const double y=high.next(low.next(frame<response.frames ? response.samples[channel][frame] : 0.0));energy+=y*y;
        }
    }
    return energy/response.channels*rate/RoomIrReferenceRate;
}
// The gain of a response at load: the cabinet's law when the core decides it is a cabinet's, the room's
// otherwise, at most RoomIrMaximumGain. A response silent in the guitar's band keeps the cabinet's law.
inline float impulseResponseGain(const ImpulseResponseData& response,bool cabinet) noexcept {
    if(cabinet)return CabinetIrGain;
    const double energy=guitarBandEnergy(response);
    if(!(energy>0))return CabinetIrGain;
    return static_cast<float>(std::min<double>(RoomIrMaximumGain,std::sqrt(RoomIrReferenceEnergy/energy)));
}
inline void levelImpulseResponse(ImpulseResponseData& response,bool cabinet) noexcept {
    const float gain=impulseResponseGain(response,cabinet);
    for(uint32_t channel=0;channel<response.channels;++channel)for(auto& sample:response.samples[channel])sample*=gain;
}

inline constexpr uint32_t WaveFormatExtensible=0xFFFE;
// Pure bounded decoder. File I/O, hash checking and revision cancellation belong
// to the caller; the cancellation functor is also checked inside long loops.
template<class Cancel> ImpulseResponseData decodeImpulseResponse(std::span<const uint8_t> bytes,Cancel cancel) {
    auto require=[](bool valid) {if(!valid)throw std::invalid_argument(npl::fill(
        npl::tr("Invalid IR WAV: RIFF PCM 16/24/32 or float32, 1–2 channels, 8–192 kHz, up to {0} seconds and {1} MiB required."),
        {std::to_string(IrMaximumSeconds),std::to_string(IrMaximumFileBytes/(1024*1024))}));};
    require(bytes.size()>=44 && bytes.size()<=IrMaximumFileBytes);
    auto u16=[&](size_t p) {return uint32_t(bytes[p]) | uint32_t(bytes[p+1])<<8;};
    auto u32=[&](size_t p) {return u16(p) | u16(p+2)<<16;};
    auto tag=[&](size_t p,const char* text) {for(size_t i=0;i<4;++i)if(bytes[p+i]!=uint8_t(text[i]))return false;return true;};
    require(tag(0,"RIFF") && tag(8,"WAVE") && u32(4)==bytes.size()-8);
    ImpulseResponseData result;
    uint32_t format=0,bits=0,align=0;size_t data=0,dataSize=0;bool haveFormat=false;
    for(size_t offset=12;offset<bytes.size();) {
        cancel();const bool header=bytes.size()-offset>=8;
        const uint64_t size=header ? u32(offset+4) : 0,start=uint64_t(offset)+8;
        // Some writers leave out the pad byte after odd data, so the next chunk starts a byte
        // early and reads as garbage; past a complete data chunk, what does not fit is ignored.
        if(data!=0 && (!header || start+size>bytes.size()))break;
        require(header && start+size<=bytes.size());
        if(tag(offset,"fmt ")) {
            require(!haveFormat && (size==16 || size>=18));haveFormat=true;
            const uint32_t extension=size>=18 ? u16(start+16) : 0;
            format=u16(start);result.channels=u16(start+2);result.sampleRate=u32(start+4);align=u16(start+12);bits=u16(start+14);
            if(format==WaveFormatExtensible) {
                // The sample format is the sub-format GUID's first two bytes when the GUID is of the PCM family.
                static constexpr uint8_t guidTail[12]{0x00,0x00,0x10,0x00,0x80,0x00,0x00,0xAA,0x00,0x38,0x9B,0x71};
                require(extension>=22 && 18+extension<=size && u16(start+18)==bits && u16(start+26)==0
                    && std::equal(guidTail,guidTail+12,bytes.begin()+(start+28)));
                format=u16(start+24);
            } else require(extension==0);
            require(result.channels>=1 && result.channels<=2 && result.sampleRate>=8000 && result.sampleRate<=IrMaximumRate);
            require(((format==1 && (bits==16 || bits==24 || bits==32)) || (format==3 && bits==32))
                && align==result.channels*(bits/8) && u32(start+8)==result.sampleRate*align);
        } else if(tag(offset,"data")) {require(data==0 && size>0);data=static_cast<size_t>(start);dataSize=static_cast<size_t>(size);}
        offset=static_cast<size_t>(start+size+(size&1));
    }
    require(haveFormat && data!=0 && dataSize%align==0);
    const uint32_t width=bits/8;const size_t stored=dataSize/align;
    auto sample=[&](size_t frame,uint32_t channel) {
        const size_t p=data+frame*align+channel*width;
        if(format==3)return std::bit_cast<float>(u32(p));
        if(bits==16)return static_cast<float>(std::bit_cast<int16_t>(static_cast<uint16_t>(u16(p))))/32768.0f;
        if(bits==24) {const uint32_t word=u16(p)|uint32_t(bytes[p+2])<<16;
            const int64_t signedValue=word&0x800000 ? int64_t(word)-0x1000000 : int64_t(word);
            return static_cast<float>(signedValue)/8388608.0f;
        }
        return static_cast<float>(std::bit_cast<int32_t>(u32(p)))/2147483648.0f;
    };
    float peak=0;
    for(size_t frame=0;frame<stored;++frame) {
        if(frame%4096==0)cancel();
        for(uint32_t channel=0;channel<result.channels;++channel) {
            const float value=sample(frame,channel);require(std::isfinite(value));peak=std::max(peak,std::abs(value));
        }
    }
    const double threshold=double(peak)*IrSilenceRatio;size_t sounding=stored;
    for(bool silent=true;silent && sounding>1;) {
        if(sounding%4096==0)cancel();
        for(uint32_t channel=0;channel<result.channels;++channel)if(double(std::abs(sample(sounding-1,channel)))>threshold)silent=false;
        if(silent)--sounding;
    }
    require(irFramesAdmitted(sounding,result.sampleRate));result.frames=static_cast<uint32_t>(sounding);
    for(uint32_t channel=0;channel<result.channels;++channel)result.samples[channel].resize(result.frames);
    for(uint32_t frame=0;frame<result.frames;++frame) {
        if(frame%4096==0)cancel();
        for(uint32_t channel=0;channel<result.channels;++channel)result.samples[channel][frame]=sample(frame,channel);
    }
    cancel();return result;
}
}
