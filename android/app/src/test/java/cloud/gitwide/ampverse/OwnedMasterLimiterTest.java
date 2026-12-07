package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.junit.Test;

public final class OwnedMasterLimiterTest {
  @Test public void limiterTelemetryCountsTheAudibleTailAfterGainMute() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.PLAYER);
    voice.writeFloat(constant(1600,4f),0,1600,voice.generation());voice.play();short[] out=new short[960];
    bus.render(out,480);long before=bus.limitedFrames();voice.gain(0);bus.render(out,480);
    assertEquals(240,bus.limitedFrames()-before);
    for(int i=0;i<480;i++)assertTrue(out[i]>0);
    for(int i=480;i<960;i++)assertEquals(0,out[i]);
  }
  @Test public void underflowCannotEmitOrReplayUnconsumedPreview() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.PLAYER);
    voice.writeFloat(constant(480,.2f),0,480,voice.generation());voice.writeFloat(constant(240,.4f),0,240,voice.generation());voice.play();
    short[] out=new short[960];bus.render(out,480);assertEquals(480,voice.positionFrames(bus.frames()));
    bus.render(out,480);assertEquals(480,voice.positionFrames(bus.frames()));
    for(int i=128;i<out.length;i++)assertEquals(0,out[i]);
    voice.writeFloat(constant(720,.6f),0,720,voice.generation());bus.render(out,480);
    assertEquals(960,voice.positionFrames(bus.frames()));
    for(int i=0;i<480;i++)assertEquals(13107,out[i]);
    for(int i=480;i<960;i++)assertEquals(19661,out[i]);
  }
  @Test public void ordinaryFaderMovesPreserveContinuousTonePhase() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.PLAYER);
    int block=480,blocks=8;float[] tone=new float[(block*blocks+240)*2];
    for(int i=0;i<tone.length/2;i++)tone[i*2]=tone[i*2+1]=(float)(.1*Math.sin(2*Math.PI*1000*i/48000));
    voice.writeFloat(tone,0,tone.length/2,voice.generation());voice.play();short[] out=new short[block*2];
    double previous=.2,error=0;int samples=0;
    for(int n=0;n<blocks;n++){
      double target=n%2==0?.2:.8;voice.gain((float)target);bus.render(out,block);
      if(n>0)for(int i=0;i<block;i++){
        double gain=i<OwnedMasterLimiter.LOOKAHEAD?previous:target;
        double expected=tone[(n*block+i)*2]*gain;
        double delta=out[i*2]/32768.-expected;error+=delta*delta;samples++;
      }
      previous=target;
    }
    assertTrue("Fader transition phase error="+Math.sqrt(error/samples),Math.sqrt(error/samples)<.0001);
    assertEquals(block*blocks,voice.positionFrames(bus.frames()));
  }
  @Test public void fastGainStepsRemainTruePeakLimited() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.PLAYER);
    int block=16,blocks=1000;float[] tone=new float[(block*blocks+240)*2];
    for(int i=0;i<tone.length/2;i++)tone[i*2]=tone[i*2+1]=(float)(.95*Math.sin(2*Math.PI*.31*i));
    voice.writeFloat(tone,0,tone.length/2,voice.generation());voice.play();
    short[] result=new short[block*blocks*2],out=new short[block*2];
    for(int n=0;n<blocks;n++){voice.gain(n%2==0?.1f:2f);bus.render(out,block);System.arraycopy(out,0,result,n*block*2,out.length);}
    double peak=reconstructedPeak(result);
    assertTrue("gain-step true peak="+peak,peak<=Math.pow(10,-1./20));
  }
  private static float[] constant(int frames,float value) {
    float[] samples=new float[frames*2];java.util.Arrays.fill(samples,value);return samples;
  }
  @Test public void previewRetainsTailWithoutInventingClockOffsets() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);
    OwnedPcmMixer.Voice v=bus.voice(OwnedPcmMixer.Source.PLAYER);
    v.writeFloat(constant(720,.25f),0,720,v.generation());v.play();
    short[] out=new short[960];bus.render(out,480);
    for(short s:out)assertEquals(8192,s);
    assertEquals(480,v.positionFrames(bus.frames()));assertEquals(240,v.queuedFrames());
    assertTrue(v.pending(bus.frames()));
    v.end();bus.render(out,240);
    for(int i=0;i<480;i++)assertEquals(8192,out[i]);
    assertEquals(720,v.positionFrames(bus.frames()));assertTrue(v.drained(bus.frames()));
  }
  @Test public void clearOrOwnerChangeDiscardsPreviewWithoutLeakingRetiredAudio() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);
    OwnedPcmMixer.Voice old=bus.voice(OwnedPcmMixer.Source.PLAYER);
    old.writeFloat(constant(1000,.4f),0,1000,old.generation());old.play();
    short[] out=new short[960];bus.render(out,480);old.flush();
    bus.render(out,480);for(int i=128;i<out.length;i++)assertEquals(0,out[i]);
    old.writeFloat(constant(1000,.4f),0,1000,old.generation());bus.render(out,480);
    bus.owner(OwnedPcmMixer.Owner.DJ);bus.render(out,480);for(int i=128;i<out.length;i++)assertEquals(0,out[i]);
  }
  @Test public void pausingOneDeckPreservesItsTailAndTheOtherDeck() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);bus.owner(OwnedPcmMixer.Owner.DJ);
    OwnedPcmMixer.Voice a=bus.voice(OwnedPcmMixer.Source.DECK_A),b=bus.voice(OwnedPcmMixer.Source.DECK_B);
    a.writeFloat(constant(2000,.2f),0,2000,a.generation());b.writeFloat(constant(2000,.3f),0,2000,b.generation());a.play();b.play();
    short[] out=new short[200];bus.render(out,100);long before=a.positionFrames(bus.frames());
    a.pause();bus.render(out,100);for(int i=128;i<out.length;i++)assertEquals(9830,out[i]);
    assertEquals(before,a.positionFrames(bus.frames()));a.play();bus.render(out,100);
    for(int i=128;i<out.length;i++)assertEquals(16384,out[i]);assertEquals(before+100,a.positionFrames(bus.frames()));
  }
  @Test public void underflowWaitsForPreviewThenEosReleasesEveryFrame() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice v=bus.voice(OwnedPcmMixer.Source.PLAYER);
    v.writeFloat(constant(100,.25f),0,100,v.generation());v.play();short[] out=new short[200];
    bus.render(out,100);assertArrayEquals(new short[200],out);assertEquals(0,v.positionFrames(bus.frames()));
    v.end();bus.render(out,100);for(int i=128;i<out.length;i++)assertEquals(8192,out[i]);
    assertEquals(100,v.positionFrames(bus.frames()));assertTrue(v.drained(bus.frames()));
  }
  @Test public void combinedHotMasterPassesIndependentOversampledMeterAndFanoutMatches() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);bus.owner(OwnedPcmMixer.Owner.DJ);
    OwnedPcmMixer.Voice a=bus.voice(OwnedPcmMixer.Source.DECK_A),b=bus.voice(OwnedPcmMixer.Source.DECK_B);
    MasterPcmQueue fanout=new MasterPcmQueue(4800);bus.fanout(fanout);
    int n=4096;float[] source=new float[n*2];
    for(int i=0;i<n;i++)source[i*2]=source[i*2+1]=(float)(1.3*Math.sin(2*Math.PI*.23*i+.71)+.6*Math.sin(2*Math.PI*.41*i));
    a.writeFloat(source,0,n,a.generation());b.writeFloat(source,0,n,b.generation());a.end();b.end();a.play();b.play();
    short[] rendered=new short[n*2],block=new short[960];
    for(int pos=0;pos<n;){int count=Math.min(480,n-pos);bus.render(block,count);System.arraycopy(block,0,rendered,pos*2,count*2);pos+=count;}
    short[] exported=new short[rendered.length];assertEquals(n,fanout.read(exported,n));assertArrayEquals(rendered,exported);
    double peak=reconstructedPeak(rendered);
    assertTrue("independent true peak="+peak,peak<=Math.pow(10,-1./20));
    assertTrue(bus.limitedFrames()>0);assertTrue(bus.heavilyLimitedFrames()>0);assertTrue(bus.maximumReductionDb()>6);
    assertTrue(a.drained(bus.frames()));assertTrue(b.drained(bus.frames()));
  }
  @Test public void scratchTakesOverAndReturnsWithoutDiscardingTheOtherDeck() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);bus.owner(OwnedPcmMixer.Owner.DJ);
    OwnedPcmMixer.Voice a=bus.voice(OwnedPcmMixer.Source.DECK_A),b=bus.voice(OwnedPcmMixer.Source.DECK_B),scratch=bus.voice(OwnedPcmMixer.Source.SCRATCH_A);
    a.writeFloat(constant(2000,.2f),0,2000,a.generation());b.writeFloat(constant(2000,.3f),0,2000,b.generation());a.play();b.play();
    short[] out=new short[200];bus.render(out,100);long held=a.positionFrames(bus.frames());
    scratch.writeFloat(constant(1000,.1f),0,1000,scratch.generation());scratch.play();bus.render(out,100);
    for(int i=128;i<out.length;i++)assertEquals(13107,out[i]);assertEquals(held,a.positionFrames(bus.frames()));
    scratch.close();bus.render(out,100);for(int i=128;i<out.length;i++)assertEquals(16384,out[i]);
    assertEquals(held+100,a.positionFrames(bus.frames()));assertEquals(300,b.positionFrames(bus.frames()));
  }
  @Test public void independentMeterIncludesDiscontinuousClearsAndSeeks() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice v=bus.voice(OwnedPcmMixer.Source.PLAYER);v.play();
    int blocks=8,n=blocks*480;short[] rendered=new short[n*2],out=new short[960];
    for(int block=0;block<blocks;block++){
      v.flush();v.writeFloat(constant(1000,block%2==0?2f:-2f),0,1000,v.generation());
      bus.render(out,480);System.arraycopy(out,0,rendered,block*960,960);
    }
    double peak=reconstructedPeak(rendered);
    assertTrue("discontinuous true peak="+peak,peak<=Math.pow(10,-1./20));
  }
  @Test public void shortEosAccountsForDeclickPresentationWithoutAddingMediaTime() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice v=bus.voice(OwnedPcmMixer.Source.PLAYER);v.play();
    short[] out=new short[960];v.writeFloat(constant(1000,.5f),0,1000,v.generation());bus.render(out,480);
    v.flush();v.writeFloat(constant(10,-.25f),0,10,v.generation());v.end();long start=bus.frames();
    bus.render(out,10);assertEquals(10,v.positionFrames(bus.frames()));assertFalse(v.drained(bus.frames()));
    assertTrue(bus.hasOwnedPcm(bus.frames()));bus.render(out,54);
    assertEquals(start+64,bus.frames());assertEquals(10,v.positionFrames(bus.frames()));assertTrue(v.drained(bus.frames()));
    assertFalse(bus.hasOwnedPcm(bus.frames()));
  }
  @Test public void limitedQueuesMustHaveRoomBeyondThePreview() {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);
    assertThrows(IllegalArgumentException.class,()->bus.voice(OwnedPcmMixer.Source.PLAYER,240));
    assertThrows(IllegalArgumentException.class,()->bus.voice(OwnedPcmMixer.Source.PLAYER,1));
    assertNotNull(bus.voice(OwnedPcmMixer.Source.PLAYER,241));
  }
  @Test public void counterSnapshotsRemainCoherentDuringRendering() throws Exception {
    OwnedPcmMixer bus=new OwnedPcmMixer(true);OwnedPcmMixer.Voice voice=bus.voice(OwnedPcmMixer.Source.PLAYER);
    voice.writeFloat(constant(32000,4f),0,32000,voice.generation());voice.end();voice.play();
    java.util.concurrent.atomic.AtomicReference<Throwable> error=new java.util.concurrent.atomic.AtomicReference<>();
    java.util.concurrent.CountDownLatch firstRendered=new java.util.concurrent.CountDownLatch(1),release=new java.util.concurrent.CountDownLatch(1);
    Thread render=new Thread(()->{try{short[] out=new short[32];for(int i=0;i<1000;i++){
      bus.render(out,16);if(i==0){firstRendered.countDown();if(!release.await(5,java.util.concurrent.TimeUnit.SECONDS))throw new AssertionError("Snapshot reader did not start");}
    }}catch(Throwable failure){error.set(failure);}});
    render.setDaemon(true);render.start();
    try {
      assertTrue(firstRendered.await(5,java.util.concurrent.TimeUnit.SECONDS));
      OwnedMasterLimiter.Snapshot previous=bus.limiterSnapshot();assertNotNull(previous);
      assertTrue(previous.heavy<=previous.limited);int observations=1;
      release.countDown();long deadline=System.nanoTime()+java.util.concurrent.TimeUnit.SECONDS.toNanos(5);
      while(render.isAlive()&&System.nanoTime()<deadline){
        OwnedMasterLimiter.Snapshot next=bus.limiterSnapshot();
        if(next!=null){assertTrue(next.heavy<=next.limited);assertTrue(next.heavy-previous.heavy<=next.limited-previous.limited);previous=next;observations++;}
        Thread.yield();
      }
      render.join(5000);assertFalse(render.isAlive());assertNull(error.get());assertTrue(observations>0);
    } finally {release.countDown();}

  }
  private static double reconstructedPeak(short[] rendered) {
    int n=rendered.length/2;double peak=0;
    for(int center=32;center<n-32;center++)for(int phase=0;phase<16;phase++){
      double value=0,norm=0;
      for(int k=-31;k<=32;k++){
        double x=k-phase/16.,sinc=Math.abs(x)<1e-12?1:Math.sin(Math.PI*x)/(Math.PI*x);
        double coefficient=sinc*(.42+.5*Math.cos(Math.PI*x/32)+.08*Math.cos(2*Math.PI*x/32));
        value+=coefficient*rendered[(center+k)*2]/32768.;norm+=coefficient;
      }
      peak=Math.max(peak,Math.abs(value/norm));
    }
    return peak;
  }
}
