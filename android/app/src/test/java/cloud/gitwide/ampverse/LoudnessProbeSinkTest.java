package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import androidx.media3.common.*;
import androidx.media3.exoplayer.audio.AudioSink;
import java.nio.*;
import java.util.*;
import org.junit.Test;

public final class LoudnessProbeSinkTest {
  @Test public void virtualReadinessTracksDecodedSilenceNotEnergyOrEmptyBuffers()throws Exception{
    List<OptionalDouble> values=new ArrayList<>();LoudnessProbeSink sink=new LoudnessProbeSink(48000,values::add);
    sink.configure(format(48000),0,null);sink.handleBuffer(ByteBuffer.allocate(0),0,1);
    assertFalse(sink.hasPendingData());assertEquals(AudioSink.CURRENT_POSITION_NOT_SET,sink.getCurrentPositionUs(false));
    sink.handleBuffer(ByteBuffer.allocate(960),0,1);assertTrue(sink.hasPendingData());assertEquals(10000,sink.getCurrentPositionUs(false));
    sink.flush();assertFalse(sink.hasPendingData());
    sink.handleBuffer(ByteBuffer.allocate(960),0,1);sink.playToEndOfStream();assertFalse(sink.hasPendingData());assertFalse(values.get(0).isPresent());sink.release();
  }
  static Format format(int rate){return new Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW).setSampleRate(rate).setChannelCount(1).setPcmEncoding(C.ENCODING_PCM_16BIT).build();}
  static ByteBuffer tone(int frames,int rate){
    ByteBuffer pcm=ByteBuffer.allocate(frames*2).order(ByteOrder.LITTLE_ENDIAN);
    for(int i=0;i<frames;i++)pcm.putShort((short)(8192*Math.sin(2*Math.PI*1000*i/rate)));
    pcm.flip();return pcm;
  }
  @Test public void boundReportsOnceWithoutHardware()throws Exception{
    List<OptionalDouble> values=new ArrayList<>();LoudnessProbeSink sink=new LoudnessProbeSink(48000,values::add);
    sink.configure(format(48000),0,null);sink.flush();
    sink.handleBuffer(tone(96000,48000),1000000,1);assertTrue(sink.isEnded());assertFalse(sink.hasPendingData());
    assertEquals(1,values.size());assertEquals(-15.05,values.get(0).getAsDouble(),.1);
    sink.playToEndOfStream();sink.handleBuffer(tone(1000,48000),3000000,1);assertEquals(1,values.size());
    sink.release();assertThrows(AudioSink.WriteException.class,()->sink.handleBuffer(tone(1,48000),0,1));
  }
  @Test public void eofDrainsResamplerAndFlushDiscardsPreviousExcerpt()throws Exception{
    List<OptionalDouble> values=new ArrayList<>();LoudnessProbeSink sink=new LoudnessProbeSink(48000*3,values::add);
    sink.configure(format(44100),0,null);assertFalse(sink.hasPendingData());
    sink.handleBuffer(tone(88200,44100),0,1);assertFalse(sink.isEnded());assertTrue(sink.hasPendingData());
    sink.playToEndOfStream();assertTrue(values.get(0).isPresent());assertFalse(sink.hasPendingData());
    sink.flush();sink.handleBuffer(ByteBuffer.allocate(88200*2),0,1);sink.playToEndOfStream();
    assertEquals(2,values.size());assertFalse(values.get(1).isPresent());sink.release();
  }
  @Test public void changedFormatsCannotSpliceMeasurements()throws Exception{
    LoudnessProbeSink sink=new LoudnessProbeSink(48000,value->{});sink.configure(format(48000),0,null);
    assertThrows(AudioSink.ConfigurationException.class,()->sink.configure(format(44100),0,null));
    assertThrows(IllegalArgumentException.class,()->sink.setSkipSilenceEnabled(true));
    assertThrows(IllegalArgumentException.class,()->sink.setPlaybackParameters(new PlaybackParameters(2)));
    sink.reset();sink.configure(format(44100),0,null);sink.release();
  }
}
