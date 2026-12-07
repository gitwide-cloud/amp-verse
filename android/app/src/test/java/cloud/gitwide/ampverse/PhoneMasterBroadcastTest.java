package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import java.io.IOException;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.junit.Test;

public final class PhoneMasterBroadcastTest {
  static final PhoneLiveSession.Identity ID =
      new PhoneLiveSession.Identity("server", "station", "library");

  static class Transport implements PhoneLiveSession.Transport {
    volatile int starts, uploads, stops;

    public PhoneLiveSession.Identity verify() {
      return ID;
    }

    public PhoneLiveSession.Started start(String previous) {
      starts++;
      return new PhoneLiveSession.Started("owned-" + starts, 0, true, true);
    }

    public long upload(String token, long sequence, byte[] data) {
      uploads++;
      return sequence + 1;
    }

    public void stop(String token) {
      stops++;
    }

    public void abort() {}
  }

  static void await(java.util.function.BooleanSupplier condition) throws Exception {
    long end = System.nanoTime() + TimeUnit.SECONDS.toNanos(3);
    while (!condition.getAsBoolean()) {
      if (System.nanoTime() > end) fail("Broadcast worker stalled");
      Thread.sleep(2);
    }
  }

  static void awaitEncoding(java.util.function.BooleanSupplier condition)throws IOException{
    try{await(condition);}catch(Exception error){throw new IOException(error);}
  }

  @Test
  public void delayedEncoderConsumerDoesNotFillTheStartupQueue() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    CountDownLatch attached = new CountDownLatch(1), consume = new CountDownLatch(1),
        inspected = new CountDownLatch(1), finish = new CountDownLatch(1);
    AtomicLong rejected = new AtomicLong(-1);
    AtomicInteger stale = new AtomicInteger(-1), fresh = new AtomicInteger(-1);
    PhoneMasterBroadcast broadcast = new PhoneMasterBroadcast(mixer,
        () -> new PhoneMasterBroadcast.Encoder() {
          public void encode(MasterPcmQueue pcm, AtomicBoolean stop,
              PhoneMasterBroadcast.PacketSink packets) throws IOException {
            attached.countDown();
            try {
              if (!consume.await(2, TimeUnit.SECONDS)) throw new IOException("Consumer fixture timed out");
              short[] samples = new short[960];
              rejected.set(pcm.rejectedFrames());
              stale.set(pcm.read(samples, 480));
              mixer.render(samples, 480);
              fresh.set(pcm.read(samples, 480));
              inspected.countDown();
              finish.await(2, TimeUnit.SECONDS);
            } catch (InterruptedException error) { throw new IOException(error); }
          }
          public void cancel() { finish.countDown(); }
          public void close() {}
        }, status -> {});
    try {
      broadcast.start(new PhoneLiveSession(ID, new Transport()), () -> true);
      assertTrue(attached.await(2, TimeUnit.SECONDS));
      short[] samples = new short[960];
      for (int n = 0; n < 100; n++) mixer.render(samples, 480);
      consume.countDown();
      assertTrue(inspected.await(2, TimeUnit.SECONDS));
      assertEquals("Scheduling startup must not spend the live queue budget", 0, rejected.get());
      assertEquals("Startup audio must not become delayed broadcast audio", 0, stale.get());
      assertEquals("Capture begins with current audio after the consumer acknowledges", 480, fresh.get());
      assertEquals(48480, mixer.frames());
    } finally {
      consume.countDown(); finish.countDown(); broadcast.close(); await(() -> !broadcast.active());
    }
  }

  @Test
  public void slowUploadDoesNotBlockCurrentPcmEncoding() throws Exception {
    OwnedPcmMixer mixer=new OwnedPcmMixer();
    CountDownLatch uploading=new CountDownLatch(1),release=new CountDownLatch(1);
    Semaphore drained=new Semaphore(0);AtomicLong rejected=new AtomicLong(-1);
    AtomicReference<MasterPcmQueue> capture=new AtomicReference<>();
    Transport transport=new Transport(){
      @Override public long upload(String token,long sequence,byte[] data){
        uploading.countDown();
        try{if(!release.await(2,TimeUnit.SECONDS))throw new AssertionError("Upload fixture timed out");}
        catch(InterruptedException error){Thread.currentThread().interrupt();}
        return super.upload(token,sequence,data);
      }
    };
    PhoneMasterBroadcast broadcast=new PhoneMasterBroadcast(mixer,()->new PhoneMasterBroadcast.Encoder(){
      public void encode(MasterPcmQueue pcm,AtomicBoolean stopped,PhoneMasterBroadcast.PacketSink packets)throws IOException{
        capture.set(pcm);packets.packet(new byte[]{1},1);short[] samples=new short[960];
        while(!stopped.get()){
          if(pcm.read(samples,480)>0)drained.release();
          rejected.set(pcm.rejectedFrames());
          Thread.yield();
        }
      }
      public void cancel(){}
      public void close(){}
    },status->{});
    try{
      broadcast.start(new PhoneLiveSession(ID,transport),()->true);
      assertTrue(uploading.await(2,TimeUnit.SECONDS));
      await(()->capture.get()!=null&&!capture.get().captureSuspended());
      short[] block=new short[960];
      for(int n=0;n<100;n++){
        mixer.render(block,480);
        assertTrue("A network wait must not block PCM encoding",drained.tryAcquire(100,TimeUnit.MILLISECONDS));
      }
      assertEquals(48000,mixer.frames());assertEquals(0,rejected.get());
    }finally{release.countDown();broadcast.close();await(()->!broadcast.active());}
  }

  @Test
  public void slowInitialClaimDoesNotConsumeTheCurrentAudioBudget() throws Exception {
    OwnedPcmMixer mixer=new OwnedPcmMixer();
    CountDownLatch claiming=new CountDownLatch(1),release=new CountDownLatch(1),
        encoded=new CountDownLatch(1),finish=new CountDownLatch(1);
    AtomicLong rejected=new AtomicLong(-1);
    Transport transport=new Transport(){
      @Override public PhoneLiveSession.Started start(String previous){
        claiming.countDown();
        try{if(!release.await(2,TimeUnit.SECONDS))throw new AssertionError("Claim fixture timed out");}
        catch(InterruptedException error){throw new AssertionError(error);}
        return super.start(previous);
      }
    };
    PhoneMasterBroadcast broadcast=new PhoneMasterBroadcast(mixer,()->new PhoneMasterBroadcast.Encoder(){
      public void encode(MasterPcmQueue pcm,AtomicBoolean stopped,PhoneMasterBroadcast.PacketSink packets)throws IOException{
        packets.packet(new byte[]{1},1);awaitEncoding(()->transport.starts==1);
        rejected.set(pcm.rejectedFrames());encoded.countDown();
        try{finish.await(2,TimeUnit.SECONDS);}catch(InterruptedException error){throw new IOException(error);}
      }
      public void cancel(){finish.countDown();}
      public void close(){}
    },status->{});
    try{
      broadcast.start(new PhoneLiveSession(ID,transport),()->true);
      assertTrue(claiming.await(2,TimeUnit.SECONDS));
      short[] block=new short[960];for(int n=0;n<100;n++)mixer.render(block,480);
      assertEquals("Local playback advances during initial authorization",48000,mixer.frames());
      release.countDown();assertTrue(encoded.await(2,TimeUnit.SECONDS));
      assertEquals("Initial control claim must not spend live audio latency",0,rejected.get());
      assertEquals(1,transport.starts);
    }finally{release.countDown();finish.countDown();broadcast.close();await(()->!broadcast.active());}
  }

  @Test
  public void slowGuardedResumeDoesNotConsumeTheCurrentAudioBudget() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    CountDownLatch resuming = new CountDownLatch(1), release = new CountDownLatch(1),
        encoded = new CountDownLatch(1), finish = new CountDownLatch(1);
    AtomicInteger instances = new AtomicInteger();
    AtomicLong rejected = new AtomicLong(-1);
    Transport transport = new Transport() {
      @Override public PhoneLiveSession.Started start(String previous) {
        if (previous != null) {
          resuming.countDown();
          try {
            if (!release.await(2, TimeUnit.SECONDS)) throw new AssertionError("Resume fixture timed out");
          } catch (InterruptedException error) { throw new AssertionError(error); }
        }
        return super.start(previous);
      }
    };
    PhoneMasterBroadcast broadcast = new PhoneMasterBroadcast(mixer, () -> {
      int instance = instances.incrementAndGet();
      return new PhoneMasterBroadcast.Encoder() {
        public void encode(MasterPcmQueue pcm, AtomicBoolean stopped, PhoneMasterBroadcast.PacketSink packets)
            throws IOException {
          packets.packet(new byte[] {1}, 1);
          awaitEncoding(()->transport.uploads>=instance);
          if (instance == 1) throw new IOException("Generated encoder interruption");
          rejected.set(pcm.rejectedFrames());
          encoded.countDown();
          try { finish.await(2, TimeUnit.SECONDS); }
          catch (InterruptedException error) { throw new IOException(error); }
        }
        public void cancel() { finish.countDown(); }
        public void close() {}
      };
    }, status -> {});
    try {
      broadcast.start(new PhoneLiveSession(ID, transport), () -> true);
      assertTrue(resuming.await(2, TimeUnit.SECONDS));
      short[] block = new short[960];
      for (int n = 0; n < 100; n++) mixer.render(block, 480);
      assertEquals("Local render keeps advancing during reconnect", 48000, mixer.frames());
      release.countDown();
      assertTrue(encoded.await(2, TimeUnit.SECONDS));
      assertEquals("Control reconnect must finish before attaching current audio", 0, rejected.get());
      assertEquals(2, transport.starts);
    } finally {
      release.countDown();finish.countDown();broadcast.close();
      await(() -> !broadcast.active());
    }
  }

  @Test(timeout = 10000)
  public void coldEncoderPreparationDoesNotFillOrAttachTheLiveQueue() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    CountDownLatch preparing = new CountDownLatch(1), ready = new CountDownLatch(1);
    AtomicBoolean prepared = new AtomicBoolean(), encoded = new AtomicBoolean();
    AtomicLong rejected = new AtomicLong(-1);
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            mixer,
            () ->
                new PhoneMasterBroadcast.Encoder() {
                  public void prepare() throws IOException {
                    preparing.countDown();
                    try {
                      // The test owns this gate and always releases it in finally/cancel.
                      // Machine scheduling before prepare is not an encoder latency assertion.
                      ready.await();
                    } catch (InterruptedException e) {
                      Thread.currentThread().interrupt();
                      throw new IOException(e);
                    }
                    prepared.set(true);
                  }

                  public void encode(
                      MasterPcmQueue pcm,
                      AtomicBoolean stop,
                      PhoneMasterBroadcast.PacketSink packets) {
                    encoded.set(true);
                    rejected.set(pcm.rejectedFrames());
                  }

                  public void cancel() {
                    ready.countDown();
                  }

                  public void close() {}
                },
            s -> {});
    try {
      broadcast.start(new PhoneLiveSession(ID, new Transport()), () -> true);
      assertTrue("Fixture must enter encoder preparation before rendering",
          preparing.await(5, TimeUnit.SECONDS));
      short[] rendered = new short[960];
      for (int block = 0; block < 100; block++) mixer.render(rendered, 480);
      ready.countDown();
      await(() -> !broadcast.active());
      assertTrue(prepared.get());
      assertTrue(encoded.get());
      assertEquals("Cold startup must not consume the live latency budget", 0, rejected.get());
      assertEquals(0, mixer.rejectedFanoutFrames());
    } finally {
      ready.countDown();
      broadcast.close();
    }
  }

  @Test
  public void encoderStartupFailureNeverClaimsOrStopsExistingHostProgram() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    Transport transport = new Transport();
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            mixer,
            () -> {
              throw new IOException("Unsupported codec");
            },
            s -> {});
    broadcast.start(new PhoneLiveSession(ID, transport), () -> true);
    await(() -> !broadcast.active());
    assertEquals(0, transport.starts);
    assertEquals(0, transport.stops);
    broadcast.close();
  }

  @Test
  public void sourceChangedDuringPreparationNeverClaimsHost() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    Transport transport = new Transport();
    AtomicBoolean selected = new AtomicBoolean(true);
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            mixer,
            () ->
                new PhoneMasterBroadcast.Encoder() {
                  public void encode(
                      MasterPcmQueue pcm,
                      AtomicBoolean stop,
                      PhoneMasterBroadcast.PacketSink packets)
                      throws IOException {
                    selected.set(false);
                    packets.packet(new byte[] {1}, 1);
                  }

                  public void cancel() {}

                  public void close() {}
                },
            s -> {});
    broadcast.start(new PhoneLiveSession(ID, transport), selected::get);
    await(() -> !broadcast.active());
    assertEquals(0, transport.starts);
    broadcast.close();
  }

  @Test
  public void oneSenderAndCancellationLeaveLocalRenderAvailable() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    Transport transport = new Transport();
    CountDownLatch encoding = new CountDownLatch(1);
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            mixer,
            () ->
                new PhoneMasterBroadcast.Encoder() {
                  public void encode(
                      MasterPcmQueue pcm,
                      AtomicBoolean stop,
                      PhoneMasterBroadcast.PacketSink packets)
                      throws IOException {
                    short[] data = new short[960];
                    // Signal readiness after acknowledging the startup capture gate,
                    // not merely after entering encode(). This fixture renders once.
                    assertEquals(0, pcm.read(data, 480));
                    encoding.countDown();
                    while (!stop.get()) {
                      if (pcm.read(data, 480) > 0) packets.packet(new byte[] {1, 2}, 2);
                      try {
                        Thread.sleep(2);
                      } catch (InterruptedException e) {
                        Thread.currentThread().interrupt();
                        return;
                      }
                    }
                  }

                  public void cancel() {}

                  public void close() {}
                },
            s -> {});
    broadcast.start(new PhoneLiveSession(ID, transport), () -> true);
    assertTrue(encoding.await(2, TimeUnit.SECONDS));
    try {
      broadcast.start(new PhoneLiveSession(ID, transport), () -> true);
      fail();
    } catch (IOException expected) {
    }
    OwnedPcmMixer.Voice voice = mixer.voice(OwnedPcmMixer.Source.PLAYER);
    short[] data = new short[960];
    java.util.Arrays.fill(data, (short) 900);
    voice.write(data, 0, 480, voice.generation());
    voice.play();
    short[] local = new short[960];
    mixer.render(local, 480);
    assertArrayEquals(data, local);
    await(() -> transport.uploads > 0);
    broadcast.stop();
    await(() -> !broadcast.active());
    assertEquals(1, transport.starts);
    assertEquals(1, transport.stops);
    broadcast.close();
  }

  @Test
  public void switchingToReceiveStopsOwnedSenderBeforeSecondPacket() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    Transport transport = new Transport();
    AtomicBoolean eligible = new AtomicBoolean(true);
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            mixer,
            () ->
                new PhoneMasterBroadcast.Encoder() {
                  public void encode(
                      MasterPcmQueue pcm,
                      AtomicBoolean stop,
                      PhoneMasterBroadcast.PacketSink packets)
                      throws IOException {
                    packets.packet(new byte[] {1}, 1);
                    awaitEncoding(()->transport.uploads==1);
                    eligible.set(false);
                    packets.packet(new byte[] {2}, 1);
                  }

                  public void cancel() {}

                  public void close() {}
                },
            s -> {});
    broadcast.start(new PhoneLiveSession(ID, transport), () -> true, eligible::get);
    await(() -> !broadcast.active());
    assertEquals(1, transport.starts);
    assertEquals(1, transport.uploads);
    assertEquals(1, transport.stops);
    broadcast.close();
  }

  @Test
  public void encoderRecoveryUsesFreshPacketsAndGuardedOwnerResume() throws Exception {
    OwnedPcmMixer mixer = new OwnedPcmMixer();
    AtomicInteger encoders = new AtomicInteger();
    AtomicReference<String> previous = new AtomicReference<>();
    Transport transport =
        new Transport() {
          @Override
          public PhoneLiveSession.Started start(String token) {
            if (token != null) previous.set(token);
            return super.start(token);
          }
        };
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            mixer,
            () -> {
              int attempt = encoders.incrementAndGet();
              return new PhoneMasterBroadcast.Encoder() {
                public void encode(
                    MasterPcmQueue pcm, AtomicBoolean stop, PhoneMasterBroadcast.PacketSink packets)
                    throws IOException {
                  packets.packet(new byte[] {(byte) attempt}, 1);
                  awaitEncoding(()->transport.uploads>=attempt);
                  if (attempt == 1) throw new IOException("Fresh stream required");
                  while (!stop.get())
                    try {
                      Thread.sleep(2);
                    } catch (InterruptedException e) {
                      Thread.currentThread().interrupt();
                      return;
                    }
                }

                public void cancel() {}

                public void close() {}
              };
            },
            s -> {});
    broadcast.start(new PhoneLiveSession(ID, transport), () -> true);
    await(() -> transport.uploads == 2);
    broadcast.stop();
    await(() -> !broadcast.active());
    assertEquals(2, encoders.get());
    assertEquals(2, transport.starts);
    assertEquals("owned-1", previous.get());
    assertEquals(1, transport.stops);
    broadcast.close();
  }

  @Test
  public void repeatedStopDoesNotAbortItsOwnGuardedCleanup() throws Exception {
    AtomicInteger aborts = new AtomicInteger();
    CountDownLatch cleaning = new CountDownLatch(1), release = new CountDownLatch(1);
    Transport transport =
        new Transport() {
          public void abort() {
            aborts.incrementAndGet();
          }

          public void stop(String token) {
            cleaning.countDown();
            try {
              release.await(2, TimeUnit.SECONDS);
            } catch (InterruptedException error) {
              Thread.currentThread().interrupt();
            }
            super.stop(token);
          }
        };
    PhoneMasterBroadcast broadcast =
        new PhoneMasterBroadcast(
            new OwnedPcmMixer(),
            () ->
                new PhoneMasterBroadcast.Encoder() {
                  public void encode(
                      MasterPcmQueue pcm,
                      AtomicBoolean stop,
                      PhoneMasterBroadcast.PacketSink packets)
                      throws IOException {
                    packets.packet(new byte[] {1}, 1);
                    while (!stop.get())
                      try {
                        Thread.sleep(2);
                      } catch (InterruptedException error) {
                        Thread.currentThread().interrupt();
                        return;
                      }
                  }

                  public void cancel() {}

                  public void close() {}
                },
            s -> {});
    try {
      broadcast.start(new PhoneLiveSession(ID, transport), () -> true);
      await(() -> transport.uploads == 1);
      broadcast.stop();
      assertTrue(cleaning.await(2, TimeUnit.SECONDS));
      broadcast.stop();
      broadcast.close();
      assertEquals(1, aborts.get());
    } finally {
      release.countDown();
      broadcast.close();
      await(() -> !broadcast.active());
    }
    assertEquals(1, transport.stops);
  }
  @Test public void remoteAvailabilityStartsOnlyAfterAcknowledgedAudioAndStopsWithBroadcast() throws Exception {
    CountDownLatch uploaded=new CountDownLatch(1),acknowledge=new CountDownLatch(1);
    java.util.List<Boolean> available=new java.util.concurrent.CopyOnWriteArrayList<>();
    Transport transport=new Transport(){@Override public long upload(String token,long sequence,byte[] data){uploaded.countDown();try{if(!acknowledge.await(2,TimeUnit.SECONDS))throw new AssertionError("Audio fixture timed out");}catch(InterruptedException error){throw new AssertionError(error);}return super.upload(token,sequence,data);}};
    PhoneMasterBroadcast broadcast=new PhoneMasterBroadcast(new OwnedPcmMixer(),()->new PhoneMasterBroadcast.Encoder(){
      public void encode(MasterPcmQueue q,AtomicBoolean cancelled,PhoneMasterBroadcast.PacketSink sink)throws IOException{sink.packet(new byte[]{1},1);while(!cancelled.get())try{Thread.sleep(2);}catch(InterruptedException error){throw new IOException(error);}}
      public void cancel(){}public void close(){}
    },text->{},available::add);
    try{broadcast.start(new PhoneLiveSession(ID,transport),()->true);assertTrue(uploaded.await(2,TimeUnit.SECONDS));assertTrue(available.isEmpty());acknowledge.countDown();await(()->available.contains(true));broadcast.stop();await(()->!broadcast.active());assertEquals(Boolean.FALSE,available.get(available.size()-1));}finally{acknowledge.countDown();broadcast.close();}
  }
}
