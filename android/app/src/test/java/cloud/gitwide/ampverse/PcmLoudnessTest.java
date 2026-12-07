package cloud.gitwide.ampverse;

import org.junit.Test;
import static org.junit.Assert.*;
public class PcmLoudnessTest {
  static PcmLoudness sine(int channels,float amplitude,int silentFrames) {
    PcmLoudness meter=new PcmLoudness(PcmLoudness.RATE,channels);
    for(int i=0;i<silentFrames;i++)meter.accept(0,0);
    for(int i=0;i<PcmLoudness.RATE*3;i++){float value=(float)(amplitude*Math.sin(2*Math.PI*1000*i/PcmLoudness.RATE));meter.accept(value,value);}
    return meter;
  }
  @Test public void publishedFullScaleMonoCalibrationAndStereoWeightsAgree() {
    double mono=sine(1,1,0).integrated().getAsDouble();
    assertEquals(-3.01,mono,.02);
    assertEquals(10*Math.log10(2),sine(2,1,0).integrated().getAsDouble()-mono,.00001);
  }
  @Test public void sourceGainChangesMeasurementWithoutChangingItsRhythm() {
    assertEquals(20*Math.log10(2),sine(2,.2f,0).integrated().getAsDouble()-sine(2,.1f,0).integrated().getAsDouble(),.00001);
  }
  @Test public void silentLeadInIsGatedAndSilenceIsNotInventedLoudness() {
    assertFalse(new PcmLoudness(PcmLoudness.RATE,2).integrated().isPresent());
    PcmLoudness silence=new PcmLoudness(PcmLoudness.RATE,2);for(int i=0;i<PcmLoudness.RATE*3;i++)silence.accept(0,0);assertFalse(silence.integrated().isPresent());
    assertEquals(sine(2,.1f,0).integrated().getAsDouble(),sine(2,.1f,PcmLoudness.RATE*2).integrated().getAsDouble(),.3);
  }
  @Test public void malformedPcmAndOversizedJobsFailExplicitly() {
    assertThrows(IllegalArgumentException.class,()->new PcmLoudness(PcmLoudness.RATE,6));
    assertThrows(IllegalArgumentException.class,()->new PcmLoudness(44100,2));
    PcmLoudness meter=new PcmLoudness(PcmLoudness.RATE,2);assertThrows(IllegalArgumentException.class,()->meter.accept(Float.NaN,0));
    for(int i=0;i<PcmLoudness.MAX_FRAMES;i++)meter.accept(0,0);
    assertThrows(IllegalStateException.class,()->meter.accept(0,0));
  }
}
