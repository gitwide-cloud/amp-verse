package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.junit.Test;

public final class OwnedScratchPcmTest {
  private static VinylPcm vinyl(){
    short[] source=new short[48000*2];java.util.Arrays.fill(source,(short)20000);
    VinylPcm pcm=new VinylPcm(source,48000,0,500);pcm.hold(1000000000);pcm.drag(240,1005000000);return pcm;
  }
  @Test public void actualScratchWorkerKeepsBoostedFloatHeadroomUntilMaster()throws Exception {
    OwnedScratchPcm worker=new OwnedScratchPcm(vinyl(),new StreamLoudness("period","song",6.0),OwnedPcmMixer.Source.SCRATCH_A);
    float[] rendered=new float[480];worker.render(rendered,240);assertTrue(rendered[0]>1);
    OwnedPcmMixer bus=new OwnedPcmMixer(true);bus.owner(OwnedPcmMixer.Owner.DJ);
    OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.SCRATCH_A);voice.gain(.25f);
    voice.writeFloat(rendered,0,240,voice.generation());voice.end();voice.play();short[] output=new short[480];bus.render(output,240);
    for(short sample:output)assertEquals(9976,sample);
    assertEquals(240,voice.positionFrames(bus.frames()));assertTrue(voice.drained(bus.frames()));
  }
  @Test public void unknownMeasurementStaysNeutralAndCannotAcceptAnotherSource()throws Exception {
    OwnedScratchPcm worker=new OwnedScratchPcm(vinyl(),new StreamLoudness("period",null),OwnedPcmMixer.Source.SCRATCH_B);
    float[] rendered=new float[480];worker.render(rendered,240);assertEquals(20000./32768,rendered[0],1e-6);
    assertThrows(IllegalArgumentException.class,()->new OwnedScratchPcm(vinyl(),new StreamLoudness("period",null),OwnedPcmMixer.Source.DECK_A));
  }
}
