package cloud.gitwide.ampverse;

import androidx.media3.common.*;
import androidx.media3.exoplayer.audio.AudioSink;
import java.nio.ByteBuffer;
import java.util.OptionalDouble;

/** Silent, bounded analysis sink. Never creates an AudioTrack or joins the playback master.
 * Decoder-thread owned; callers marshal completion to their own job handler.
 */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class LoudnessProbeSink implements AudioSink {
  interface Completion { void finished(OptionalDouble lufs); }
  private final int maximumFrames;
  private final Completion completion;
  private LoudnessProbePcm pcm;
  private Format format;
  private long position=C.TIME_UNSET;
  private boolean done,released;
  private volatile int observedFrames;
  int measuredFrames(){return observedFrames;}
  private AudioAttributes attributes=AudioAttributes.DEFAULT;
  LoudnessProbeSink(int maximumFrames,Completion completion){
    if(maximumFrames<19200||maximumFrames>PcmLoudness.MAX_FRAMES||completion==null)
      throw new IllegalArgumentException("Invalid loudness excerpt");
    this.maximumFrames=maximumFrames;this.completion=completion;
  }
  @Override public boolean supportsFormat(Format f){return getFormatSupport(f)!=SINK_FORMAT_UNSUPPORTED;}
  @Override public int getFormatSupport(Format f){
    return MimeTypes.AUDIO_RAW.equals(f.sampleMimeType)&&f.pcmEncoding==C.ENCODING_PCM_16BIT
        &&(f.channelCount==1||f.channelCount==2)&&f.sampleRate>=8000&&f.sampleRate<=192000
        ?SINK_FORMAT_SUPPORTED_DIRECTLY:SINK_FORMAT_UNSUPPORTED;
  }
  @Override public void configure(Format next,int size,int[] mapping)throws ConfigurationException{
    if(released||!supportsFormat(next)||mapping!=null)throw new ConfigurationException("Loudness probe requires mono/stereo PCM16",next);
    // An excerpt cannot silently splice two decoder formats into one measurement.
    if(format!=null){if(!format.equals(next))throw new ConfigurationException("Loudness format changed within excerpt",next);return;}
    try{pcm=new LoudnessProbePcm(next.sampleRate,next.channelCount,maximumFrames);format=next;}
    catch(Exception invalid){throw new ConfigurationException(invalid,next);}
  }
  @Override public boolean handleBuffer(ByteBuffer buffer,long pts,int encodedCount)throws WriteException{
    if(released||pcm==null)throw new WriteException(-1,format,false);
    if(done){buffer.position(buffer.limit());return true;}
    int count=buffer.remaining()/(format.channelCount*2);
    try{pcm.accept(buffer);observedFrames=pcm.frames();if(count>0)position=pts+count*1000000L/format.sampleRate;if(pcm.complete())finish();}
    catch(RuntimeException invalid){throw new WriteException(-1,format,false);}
    return true;
  }
  private void finish(){if(!done&&pcm!=null){pcm.end();done=true;completion.finished(pcm.result());}}
  @Override public void playToEndOfStream(){if(!released)finish();}
  @Override public boolean isEnded(){return done;}
  // Media3 uses this in renderer readiness. After consuming PCM, keep the
  // analysis clock eligible until EOS; reporting false can trap BUFFERING at
  // position zero after draining the loader's currently available input.
  // Position still advances only from actual decoded timestamps, never a timer.
  @Override public boolean hasPendingData(){return !released&&!done&&position!=C.TIME_UNSET;}
  @Override public long getCurrentPositionUs(boolean ended){return position==C.TIME_UNSET?CURRENT_POSITION_NOT_SET:position;}
  @Override public void flush(){
    if(pcm!=null)pcm.close();pcm=null;position=C.TIME_UNSET;done=false;observedFrames=0;
    if(format!=null&&!released)try{pcm=new LoudnessProbePcm(format.sampleRate,format.channelCount,maximumFrames);}
    catch(Exception invalid){throw new IllegalStateException("Loudness format no longer supported",invalid);}
  }
  @Override public void reset(){format=null;flush();}
  @Override public void release(){if(!released){released=true;reset();}}
  @Override public void setListener(Listener listener){}
  @Override public void play(){}
  @Override public void pause(){}
  @Override public void handleDiscontinuity(){}
  @Override public void setPlaybackParameters(PlaybackParameters parameters){
    if(!PlaybackParameters.DEFAULT.equals(parameters))throw new IllegalArgumentException("Loudness probe runs at original speed");
  }
  @Override public PlaybackParameters getPlaybackParameters(){return PlaybackParameters.DEFAULT;}
  @Override public void setSkipSilenceEnabled(boolean enabled){if(enabled)throw new IllegalArgumentException("Loudness probe preserves silence");}
  @Override public boolean getSkipSilenceEnabled(){return false;}
  @Override public void setAudioAttributes(AudioAttributes value){attributes=value;}
  @Override public AudioAttributes getAudioAttributes(){return attributes;}
  @Override public void setAudioSessionId(int id){}
  @Override public void setAuxEffectInfo(AuxEffectInfo effect){}
  @Override public long getAudioTrackBufferSizeUs(){return 0;}
  @Override public void enableTunnelingV21(){throw new IllegalStateException("Analysis has no audio device");}
  @Override public void disableTunneling(){}
  @Override public void setVolume(float volume){}
}
