package cloud.gitwide.ampverse;

import androidx.media3.common.C;
import androidx.media3.common.audio.AudioProcessor;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/** One scratch worker's immutable gain and floating DSP path, before master quantization. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class OwnedScratchPcm {
  private final VinylPcm vinyl;
  private final AudioDsp dsp;
  private final short[] raw=new short[480];
  private final ByteBuffer input=ByteBuffer.allocateDirect(960).order(ByteOrder.LITTLE_ENDIAN);
  OwnedScratchPcm(VinylPcm vinyl,StreamLoudness normalization,OwnedPcmMixer.Source source)
      throws AudioProcessor.UnhandledAudioFormatException {
    if(normalization==null||(source!=OwnedPcmMixer.Source.SCRATCH_A&&source!=OwnedPcmMixer.Source.SCRATCH_B))
      throw new IllegalArgumentException("Scratch source and its prepared gain required");
    this.vinyl=vinyl;dsp=new AudioDsp(false,source,true);dsp.streamGain(normalization.linear);
    dsp.configure(new AudioProcessor.AudioFormat(48000,2,C.ENCODING_PCM_16BIT));dsp.flush();
  }
  void render(float[] output,int frames) {
    if(frames<0||frames>240||output.length<frames*2)throw new IllegalArgumentException("Invalid scratch block");
    vinyl.render(raw,frames);input.clear();
    for(int i=0;i<frames*2;i++)input.putShort(raw[i]);input.flip();dsp.queueInput(input);
    ByteBuffer processed=dsp.getOutput().order(ByteOrder.LITTLE_ENDIAN);
    if(processed.remaining()!=frames*8)throw new IllegalStateException("Scratch DSP changed frame count");
    for(int i=0;i<frames*2;i++)output[i]=processed.getFloat();
  }
}
