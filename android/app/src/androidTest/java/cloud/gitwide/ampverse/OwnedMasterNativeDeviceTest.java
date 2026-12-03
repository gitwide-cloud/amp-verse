package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import android.content.Context;
import android.content.SharedPreferences;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.net.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Disposable emulator + isolated actual host only; not physical speaker/latency acceptance. */
@RunWith(AndroidJUnit4.class)
public final class OwnedMasterNativeDeviceTest {
  private static final String SERVER = "http://127.0.0.1:28987", PASSWORD = "android-owned-fixture";

  private static void await(java.util.function.BooleanSupplier ready, long milliseconds)
      throws Exception {
    long deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(milliseconds);
    while (!ready.getAsBoolean()) {
      if (System.nanoTime() > deadline) fail("Native owned-master fixture timed out");
      Thread.sleep(10);
    }
  }

  private static JSONObject status() throws Exception {
    HttpURLConnection connection =
        (HttpURLConnection) new URL(SERVER + "/api/status").openConnection();
    connection.setConnectTimeout(1500);
    connection.setReadTimeout(2000);
    connection.setRequestProperty("x-amp-password", PASSWORD);
    try (InputStream input = connection.getInputStream();
        ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
      byte[] buffer = new byte[4096];
      int n;
      while ((n = input.read(buffer)) != -1) bytes.write(buffer, 0, n);
      return new JSONObject(bytes.toString("UTF-8"));
    } finally {
      connection.disconnect();
    }
  }

  private static Set<String> audioFiles(File root) {
    Set<String> names = new HashSet<>();
    File[] files = root.listFiles();
    if (files != null)
      for (File file : files) {
        if (file.isDirectory()) names.addAll(audioFiles(file));
        else if (file.getName().matches("(?i).*(\\.pcm|\\.wav|\\.mp3|\\.m4a|\\.flac)$")
            || file.getName().startsWith("fk_pipe")) names.add(file.getAbsolutePath());
      }
    return names;
  }

  @Test(timeout = 35000)
  public void generatedMasterUsesActualNativeMp3AndGuardedHttpWithoutSavedAudio() throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue(
        "Isolated native fixture argument is required", !endpoint.isEmpty());
    assertEquals("Never run this test against a household server", SERVER, endpoint);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    SharedPreferences settings = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = settings.getBoolean("owned-pcm-master-candidate", false);
    settings.edit().putBoolean("owned-pcm-master-candidate", true).commit();
    Set<String> before = audioFiles(context.getCacheDir());
    OwnedAudioOutput output = new OwnedAudioOutput();
    PhoneMasterBroadcast broadcast = null;
    List<OwnedPcmMixer.Voice> voices = new ArrayList<>();
    AtomicInteger uploads = new AtomicInteger();
    AtomicInteger starts = new AtomicInteger();
    AtomicLong preparationMs = new AtomicLong(-1), firstPacketMs = new AtomicLong(-1),
        maxControlMs = new AtomicLong(), maxUploadMs = new AtomicLong();
    AtomicReference<byte[]> latest = new AtomicReference<>();
    AtomicReference<String> lastEvent = new AtomicReference<>("");
    AtomicReference<Throwable> encoderFailure = new AtomicReference<>();
    try {
      JSONObject snapshot = status();
      assertFalse("Fixture must start idle", snapshot.optBoolean("running"));
      PhoneLiveSession.Identity identity =
          new PhoneLiveSession.Identity(
              snapshot.getString("server_id"),
              snapshot.getString("station_id"),
              snapshot.getString("library_id"));
      PhoneLiveHttpTransport actual = new PhoneLiveHttpTransport(SERVER, PASSWORD, identity);
      PhoneLiveSession.Transport counted =
          new PhoneLiveSession.Transport() {
            public PhoneLiveSession.Identity verify() throws IOException {
              long began = System.nanoTime();
              try { return actual.verify(); }
              finally { maxControlMs.accumulateAndGet(TimeUnit.NANOSECONDS.toMillis(System.nanoTime()-began), Math::max); }
            }

            public PhoneLiveSession.Started start(String previous) throws IOException {
              starts.incrementAndGet();long began = System.nanoTime();
              try { return actual.start(previous); }
              finally { maxControlMs.accumulateAndGet(TimeUnit.NANOSECONDS.toMillis(System.nanoTime()-began), Math::max); }
            }

            public long upload(String token, long sequence, byte[] data) throws IOException {
              long began = System.nanoTime(), next;
              try { next = actual.upload(token, sequence, data); }
              finally { maxUploadMs.accumulateAndGet(TimeUnit.NANOSECONDS.toMillis(System.nanoTime()-began), Math::max); }
              latest.set(data.clone());
              uploads.incrementAndGet();
              return next;
            }

            public void stop(String token) throws IOException {
              actual.stop(token);
            }

            public void abort() {
              actual.abort();
            }
          };
      output.mixer.owner(OwnedPcmMixer.Owner.DJ);
      output.mixer.masterGain(.5f);
      output.prepare();
      assertTrue(output.ready());
      OwnedPcmMixer.Voice a = output.mixer.voice(OwnedPcmMixer.Source.DECK_A),
          b = output.mixer.voice(OwnedPcmMixer.Source.DECK_B),
          pad = output.mixer.voice(OwnedPcmMixer.Source.SAMPLER),
          scratch = output.mixer.voice(OwnedPcmMixer.Source.SCRATCH_A);
      Collections.addAll(voices, a, b, pad, scratch);
      a.play();
      b.play();
      pad.play();
      try {
        output.mixer.voice(OwnedPcmMixer.Source.PRIVATE_CUE);
        fail("Cue cannot enter broadcast master");
      } catch (IllegalArgumentException expected) {
      }
      broadcast =
          new PhoneMasterBroadcast(
              output.mixer,
              () -> {
                try {
                  PhoneMasterBroadcast.Encoder nativeEncoder =
                      (PhoneMasterBroadcast.Encoder)
                          Class.forName("cloud.gitwide.ampverse.FullPhoneMp3Encoder")
                              .getDeclaredConstructor(Context.class)
                              .newInstance(context);
                  return new PhoneMasterBroadcast.Encoder() {
                    public void prepare() throws IOException {
                      long began = System.nanoTime();
                      try {
                        nativeEncoder.prepare();
                      } catch (IOException error) {
                        encoderFailure.set(error);
                        throw error;
                      } finally {
                        preparationMs.set(TimeUnit.NANOSECONDS.toMillis(System.nanoTime()-began));
                      }
                    }

                    public void encode(
                        MasterPcmQueue pcm,
                        AtomicBoolean cancel,
                        PhoneMasterBroadcast.PacketSink packets)
                        throws IOException {
                      try {
                        long began = System.nanoTime();
                        nativeEncoder.encode(pcm, cancel, (packet,count)->{
                          firstPacketMs.compareAndSet(-1,TimeUnit.NANOSECONDS.toMillis(System.nanoTime()-began));
                          packets.packet(packet,count);
                        });
                      } catch (IOException error) {
                        encoderFailure.set(error);
                        throw error;
                      }
                    }

                    public void cancel() {
                      nativeEncoder.cancel();
                    }

                    public void close() {
                      nativeEncoder.close();
                    }
                  };
                } catch (ReflectiveOperationException error) {
                  throw new IOException("Full native encoder unavailable", error);
                }
              },
              lastEvent::set);
      broadcast.start(new PhoneLiveSession(identity, counted), () -> true);
      for (int block = 0; block < 600; block++) {
        boolean vinyl = block >= 200 && block < 300;
        if (vinyl) scratch.play();
        else scratch.pause();
        for (int voice = 0; voice < 4; voice++) {
          if ((voice == 0 && vinyl) || (voice == 3 && !vinyl)) continue;
          OwnedPcmMixer.Voice target = voices.get(voice);
          short[] pcm = new short[960];
          double frequency = new double[] {440, 880, 1760, 1320}[voice];
          for (int frame = 0; frame < 480; frame++) {
            short value =
                (short) (3000 * Math.sin(2 * Math.PI * frequency * (block * 480 + frame) / 48000));
            pcm[frame * 2] = pcm[frame * 2 + 1] = value;
          }
          int offset = 0;
          long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(1);
          while (offset < 480) {
            offset += target.write(pcm, offset, 480 - offset, target.generation());
            if (offset < 480) {
              if (System.nanoTime() > deadline) fail("Generated source stalled");
              Thread.sleep(1);
            }
          }
        }
        Thread.sleep(10);
      }
      Throwable problem = broadcast.failure()!=null?broadcast.failure():encoderFailure.get();
      String diagnostic = "";
      for (int depth = 0; problem != null && depth < 4; depth++, problem = problem.getCause())
        diagnostic += " / " + problem;
      assertTrue(
          "Native MP3/HTTP never delivered: " + lastEvent.get() + diagnostic
              + " [uploads=" + uploads.get() + " starts=" + starts.get()
              + " preparationMs=" + preparationMs.get() + " firstPacketMs=" + firstPacketMs.get()
              + " maxControlMs=" + maxControlMs.get() + " maxUploadMs=" + maxUploadMs.get() + "]",
          uploads.get() > 50);
      assertTrue("Sender stopped after delivery: " + lastEvent.get() + diagnostic
          + " [uploads=" + uploads.get() + " starts=" + starts.get()
          + " maxControlMs=" + maxControlMs.get() + " maxUploadMs=" + maxUploadMs.get() + "]",
          broadcast.active());
      assertTrue("Server went off air after delivery: " + lastEvent.get() + diagnostic,
          status().optBoolean("on_air"));
      // An explicitly replaced session must survive the old sender's upload/cleanup.
      PhoneLiveSession replacement =
          new PhoneLiveSession(identity, new PhoneLiveHttpTransport(SERVER, PASSWORD, identity));
      replacement.begin();
      PhoneMasterBroadcast current = broadcast;
      await(() -> !current.active(), 4000);
      replacement.send(latest.get(), latest.get().length);
      assertTrue(status().optBoolean("on_air"));
      replacement.finish();
      assertTrue(replacement.stopAcknowledged());
      assertFalse(status().optBoolean("running"));
      for (String filename : audioFiles(context.getCacheDir()))
        assertTrue(
            "Native live output left saved audio or a FIFO behind: " + filename,
            before.contains(filename));
    } finally {
      if (broadcast != null) {
        broadcast.stop();
        PhoneMasterBroadcast current = broadcast;
        await(() -> !current.active(), 4000);
        broadcast.close();
      }
      for (OwnedPcmMixer.Voice voice : voices) voice.close();
      output.close();
      settings.edit().putBoolean("owned-pcm-master-candidate", previous).commit();
    }
  }
  @Test(timeout=25000)
  public void nativePhoneMixIsServedDirectlyToAReceiverWithoutAnAmpServer()throws Exception{
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();Set<String> before=audioFiles(context.getCacheDir());
    OwnedAudioOutput output=new OwnedAudioOutput();PhoneMasterBroadcast broadcast=null;OwnedPcmMixer.Voice voice=null;AtomicBoolean stop=new AtomicBoolean();Thread feed=null;
    try(PhoneAudioStream stream=new PhoneAudioStream(InetAddress.getByName("127.0.0.1"))){
      output.mixer.owner(OwnedPcmMixer.Owner.DJ);output.prepare();assertTrue(output.ready());voice=output.mixer.voice(OwnedPcmMixer.Source.DECK_A);voice.play();
      broadcast=new PhoneMasterBroadcast(output.mixer,()->{try{return (PhoneMasterBroadcast.Encoder)Class.forName("cloud.gitwide.ampverse.FullPhoneMp3Encoder").getDeclaredConstructor(Context.class).newInstance(context);}catch(ReflectiveOperationException error){throw new IOException(error);}},text->{});
      broadcast.start(new PhoneLiveSession(PhoneAudioStream.IDENTITY,stream),()->true);
      final OwnedPcmMixer.Voice source=voice;
      feed=new Thread(()->{try{for(int block=0;block<2000&&!stop.get();block++){short[] pcm=new short[960];for(int n=0;n<480;n++)pcm[n*2]=pcm[n*2+1]=(short)(4000*Math.sin(2*Math.PI*440*(block*480+n)/48000));int offset=0;while(offset<480&&!stop.get()){offset+=source.write(pcm,offset,480-offset,source.generation());if(offset<480)Thread.sleep(1);}Thread.sleep(10);}}catch(InterruptedException ended){Thread.currentThread().interrupt();}},"native-direct-cast-tone");feed.start();
      URL url=new URL(stream.url("127.0.0.1"));HttpURLConnection receiver=(HttpURLConnection)url.openConnection();receiver.setConnectTimeout(2000);receiver.setReadTimeout(12000);
      try{assertEquals(200,receiver.getResponseCode());assertEquals("audio/mpeg",receiver.getContentType());byte[] received=new byte[8192];int count=0;try(InputStream audio=receiver.getInputStream()){while(count<received.length){int n=audio.read(received,count,received.length-count);assertTrue(n>0);count+=n;}}boolean frame=false;for(int n=0;n<count-1;n++)if((received[n]&255)==255&&(received[n+1]&224)==224){frame=true;break;}assertTrue("Receiver must get native MP3 frames from the actual master",frame);}finally{receiver.disconnect();}
      broadcast.stop();PhoneMasterBroadcast current=broadcast;await(()->!current.active(),4000);for(String filename:audioFiles(context.getCacheDir()))assertTrue("Direct casting must not save audio",before.contains(filename));
    }finally{stop.set(true);if(feed!=null){feed.interrupt();feed.join(1000);}if(broadcast!=null)broadcast.close();if(voice!=null)voice.close();output.close();}
  }
}
