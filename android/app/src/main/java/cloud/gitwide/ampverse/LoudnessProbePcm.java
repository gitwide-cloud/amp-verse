package cloud.gitwide.ampverse;

import androidx.media3.common.C;
import androidx.media3.common.audio.AudioProcessor;
import androidx.media3.common.audio.SonicAudioProcessor;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.OptionalDouble;

/** Analysis-only decoder adapter: preserves channel weighting, resamples before K filtering.
 * One instance belongs to one excerpt. No AudioTrack, playback gain, EQ or source writes.
 */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class LoudnessProbePcm {
  private final SonicAudioProcessor sonic=new SonicAudioProcessor();
  private final PcmLoudness meter;
  private final int channels,limit;
  private int frames;
  private boolean ended,closed;

  LoudnessProbePcm(int rate,int channels,int maximumFrames) throws AudioProcessor.UnhandledAudioFormatException {
    if(rate<8000||rate>192000||(channels!=1&&channels!=2)||maximumFrames<19200||maximumFrames>PcmLoudness.MAX_FRAMES)
      throw new IllegalArgumentException("Unsupported loudness probe format or bound");
    this.channels=channels;limit=maximumFrames;meter=new PcmLoudness(48000,channels);
    sonic.setOutputSampleRateHz(48000);
    AudioProcessor.AudioFormat output=sonic.configure(new AudioProcessor.AudioFormat(rate,channels,C.ENCODING_PCM_16BIT));
    if(output.sampleRate!=48000||output.channelCount!=channels||output.encoding!=C.ENCODING_PCM_16BIT)
      throw new IllegalArgumentException("Loudness resampler output changed");
    sonic.flush();
  }
  void accept(ByteBuffer pcm) {
    if(closed||ended)throw new IllegalStateException("Loudness excerpt is closed");
    if(pcm.remaining()%(channels*2)!=0)throw new IllegalArgumentException("Incomplete decoded PCM frame");
    if(complete()){pcm.position(pcm.limit());return;}
    // Media3 leaves a unity-rate Sonic processor inactive; do not queue into it.
    if(sonic.isActive()){
      int end=pcm.limit();
      try{
        // Bound Sonic's temporary storage/work independently of decoder buffer size.
        while(pcm.position()<end&&!complete()){
          pcm.limit(pcm.position()+Math.min(end-pcm.position(),2048*channels*2));
          sonic.queueInput(pcm);consume(sonic.getOutput());
        }
      }finally{pcm.limit(end);}
      pcm.position(end);
    }else consume(pcm);
  }
  private void consume(ByteBuffer pcm) {
    pcm.order(ByteOrder.LITTLE_ENDIAN);
    while(pcm.hasRemaining()&&frames<limit){
      float left=pcm.getShort()/32768f,right=channels==2?pcm.getShort()/32768f:0;
      meter.accept(left,right);frames++;
    }
    pcm.position(pcm.limit());
  }
  void end() {
    if(closed)throw new IllegalStateException("Loudness excerpt is closed");
    if(ended)return;
    if(sonic.isActive()){sonic.queueEndOfStream();consume(sonic.getOutput());}
    ended=true;
  }
  boolean complete(){return frames==limit;}
  int frames(){return frames;}
  OptionalDouble result(){
    if(closed||!ended&&!complete())throw new IllegalStateException("Loudness excerpt is not finished");
    return meter.integrated();
  }
  void close(){closed=true;sonic.reset();}
}
