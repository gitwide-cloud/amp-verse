package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import java.nio.*;
import org.junit.Test;

public final class LoudnessProbePcmTest {
  private static double measure(int rate,int channels,int chunk) throws Exception {
    LoudnessProbePcm probe=new LoudnessProbePcm(rate,channels,48000*3);
    int total=rate*2;
    for(int start=0;start<total;start+=chunk){
      int count=Math.min(chunk,total-start);
      ByteBuffer pcm=ByteBuffer.allocateDirect(count*channels*2).order(ByteOrder.LITTLE_ENDIAN);
      for(int i=0;i<count;i++)for(int channel=0;channel<channels;channel++)
        pcm.putShort((short)Math.round(.25*32767*Math.sin(2*Math.PI*1000*(start+i)/rate)));
      pcm.flip();probe.accept(pcm);assertFalse(pcm.hasRemaining());
    }
    // Sonic's rational-rate EOS rounding can retain one additional output frame.
    probe.end();assertTrue(Math.abs(96000-probe.frames())<=1);double value=probe.result().getAsDouble();probe.close();return value;
  }
  @Test public void actualMedia3ResamplingPreservesLoudnessAndChannelWeight() throws Exception {
    double mono=measure(48000,1,997);
    assertEquals(mono,measure(44100,1,733),.08);
    assertEquals(mono,measure(96000,1,2048),.08);
    assertEquals(3.0103,measure(44100,2,733)-measure(44100,1,733),.001);
  }
  @Test public void partitioningDoesNotChangeMeasurement() throws Exception {
    assertEquals(measure(44100,2,733),measure(44100,2,4096),.0001);
  }
  @Test public void boundSilenceAndLifecycleAreExplicit() throws Exception {
    LoudnessProbePcm probe=new LoudnessProbePcm(48000,1,19200);
    assertThrows(IllegalStateException.class,probe::result);
    probe.accept(ByteBuffer.allocate(48000*2));assertTrue(probe.complete());assertEquals(19200,probe.frames());
    assertFalse(probe.result().isPresent());probe.end();probe.end();probe.close();
    assertThrows(IllegalStateException.class,()->probe.accept(ByteBuffer.allocate(2)));
    assertThrows(IllegalStateException.class,probe::result);
  }
  @Test public void partialFramesAndUnsupportedChannelsReject() throws Exception {
    LoudnessProbePcm probe=new LoudnessProbePcm(44100,2,48000);
    assertThrows(IllegalArgumentException.class,()->probe.accept(ByteBuffer.allocate(2)));
    assertThrows(IllegalArgumentException.class,()->new LoudnessProbePcm(44100,6,48000));
    probe.close();
  }
  @Test public void oversizedDecoderBufferStillHonorsExcerptBound() throws Exception {
    LoudnessProbePcm probe=new LoudnessProbePcm(8000,2,19200);
    ByteBuffer pcm=ByteBuffer.allocate(8000*4*20);int end=pcm.limit();
    probe.accept(pcm);assertEquals(end,pcm.limit());assertEquals(end,pcm.position());
    assertEquals(19200,probe.frames());assertFalse(probe.result().isPresent());probe.close();
  }
}
