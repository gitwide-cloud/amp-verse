package cloud.gitwide.ampverse;

import java.util.OptionalDouble;

/** Bounded BS.1770 K-weighted/gated loudness at 48 kHz, before playback gain/EQ.
 * Independent implementation of ITU-R BS.1770-5 Annex1 (48k filter tables).
 * https://www.itu.int/rec/R-REC-BS.1770-5-202311-I
 * A decoder adapter must resample to 48k first. This is a loudness meter, not a
 * true-peak detector; output peaks belong to the shared master limiter/meter.
 */
final class PcmLoudness {
  static final int RATE=48000, MAX_FRAMES=RATE*30;
  private static final int WINDOW=19200,HOP=4800;
  private static final double ABSOLUTE=Math.pow(10,(-70+.691)/10);
  private final int channels;
  private final double[] window=new double[WINDOW],blocks=new double[300];
  private final Filter shelf=new Filter(1.53512485958697,-2.69169618940638,1.19839281085285,-1.69065929318241,.73248077421585);
  private final Filter highPass=new Filter(1,-2,1,-1.99004745483398,.99007225036621);
  private int frames,count;
  private double sum;

  PcmLoudness(int rate,int channels) {
    if(rate!=RATE||channels!=1&&channels!=2)throw new IllegalArgumentException("Loudness probe requires mono or stereo PCM");
    this.channels=channels;
  }
  /** One normalized source frame. The second sample is unused for mono. */
  void accept(float first,float second) {
    if(frames==MAX_FRAMES)throw new IllegalStateException("Loudness probe exceeds thirty seconds");
    if(!Float.isFinite(first)||(channels==2&&!Float.isFinite(second)))
      throw new IllegalArgumentException("Invalid source PCM in loudness probe");
    double energy=0;
    for(int channel=0;channel<channels;channel++) {
      double filtered=highPass.process(shelf.process(channel==0?first:second,channel),channel);
      energy+=filtered*filtered;
    }
    int slot=frames%WINDOW;sum+=energy-window[slot];window[slot]=energy;frames++;
    if(frames>=WINDOW&&(frames-WINDOW)%HOP==0)blocks[count++]=Math.max(0,sum/WINDOW);
  }
  /** Empty means no measurable gated program, never a fabricated -70 LUFS. */
  OptionalDouble integrated() {
    double total=0;int included=0;
    for(int i=0;i<count;i++)if(blocks[i]>ABSOLUTE){total+=blocks[i];included++;}
    if(included==0)return OptionalDouble.empty();
    double relative=total/included*.1;total=0;included=0;
    for(int i=0;i<count;i++)if(blocks[i]>ABSOLUTE&&blocks[i]>relative){total+=blocks[i];included++;}
    if(included==0)return OptionalDouble.empty();
    double measured=-.691+10*Math.log10(total/included);
    return Double.isFinite(measured)?OptionalDouble.of(measured):OptionalDouble.empty();
  }
  private static final class Filter {
    final double b0,b1,b2,a1,a2;
    final double[] s1=new double[2],s2=new double[2];
    Filter(double b0,double b1,double b2,double a1,double a2){this.b0=b0;this.b1=b1;this.b2=b2;this.a1=a1;this.a2=a2;}
    double process(double input,int channel){double output=b0*input+s1[channel];s1[channel]=b1*input-a1*output+s2[channel];s2[channel]=b2*input-a2*output;return output;}
  }
}
