package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import android.content.*;
import android.net.Uri;
import android.widget.CheckBox;
import androidx.media3.common.*;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Generated local-input fixture on a disposable emulator, never household application data. */
@RunWith(AndroidJUnit4.class)
@androidx.annotation.OptIn(markerClass = androidx.media3.common.util.UnstableApi.class)
public final class OwnedMixerSettingsDeviceTest {
  private static void main(Runnable action) {
    InstrumentationRegistry.getInstrumentation().runOnMainSync(action);
  }

  private static void await(java.util.function.BooleanSupplier condition) throws Exception {
    long end = System.nanoTime() + TimeUnit.SECONDS.toNanos(8);
    while (!condition.getAsBoolean()) {
      if (System.nanoTime() > end) {AtomicReference<String> diagnostic=new AtomicReference<>("unavailable");main(()->{Player p=PlaybackService.player();DjEngine d=PlaybackService.existingDj();diagnostic.set("owner="+PlaybackService.owner()+" player="+(p==null?"none":p.getPlayWhenReady()+"/"+p.isPlaying()+"/"+p.getPlaybackSuppressionReason()+"/"+p.getCurrentPosition()+" state="+p.getPlaybackState()+" items="+p.getMediaItemCount()+" error="+p.getPlayerError())+" dj0="+(d==null?"none":d.decks[0].getPlayWhenReady()+"/"+d.decks[0].isPlaying()+"/"+d.decks[0].getCurrentPosition())+" ownedPcm="+(PlaybackService.ownedOutput()!=null&&PlaybackService.ownedOutput().hasOwnedPcm())+" frames="+(PlaybackService.ownedOutput()==null?-1:PlaybackService.ownedOutput().presentedFrames()));});fail("Mixer settings fixture timed out: "+diagnostic.get());}
      Thread.sleep(30);
    }
  }

  @SuppressWarnings("deprecation")
  private static android.app.ActivityManager.RunningServiceInfo playbackServiceInfo(Context context){
    android.app.ActivityManager manager=(android.app.ActivityManager)context.getSystemService(Context.ACTIVITY_SERVICE);
    for(android.app.ActivityManager.RunningServiceInfo service:manager.getRunningServices(100))
      if(service.service.getClassName().equals(PlaybackService.class.getName()))
        return service;
    return null;
  }
  private static String playbackServiceStatus(Context context){
    android.app.ActivityManager.RunningServiceInfo service=playbackServiceInfo(context);
    return service==null?" service-not-running":" foreground="+service.foreground+" started="+service.started+" clients="+service.clientCount;
  }

  /** Exercise the actual notification's platform token, not a direct decoder call. */
  private static void assertNotificationTransport(Context context,String expectedId) throws Exception {
    AtomicReference<android.media.session.MediaSession.Token> expected=new AtomicReference<>();
    main(()->{
      try {
        java.lang.reflect.Field field=PlaybackService.class.getDeclaredField("instance");field.setAccessible(true);
        PlaybackService service=(PlaybackService)field.get(null);
        java.util.List<androidx.media3.session.MediaSession> sessions=new java.util.ArrayList<>(service.getSessions());
        java.lang.reflect.Field primary=PlaybackService.class.getDeclaredField("session");primary.setAccessible(true);
        sessions.add((androidx.media3.session.MediaSession)primary.get(service));
        for(androidx.media3.session.MediaSession item:sessions)
          if(item.getId().equals(expectedId))expected.set(item.getPlatformToken());
        assertNotNull("Expected playback session exists",expected.get());
      }catch(ReflectiveOperationException error){throw new AssertionError(error);}
    });
    android.app.NotificationManager manager=(android.app.NotificationManager)context.getSystemService(Context.NOTIFICATION_SERVICE);
    try{await(()->{
      android.service.notification.StatusBarNotification[] notices=manager.getActiveNotifications();
      android.app.ActivityManager.RunningServiceInfo service=playbackServiceInfo(context);
      // A normal notification refresh can replace its foreground bit while the
      // OS still runs the service in foreground. Assert that actual lifecycle
      // state, rather than inferring it from mutable notification decoration.
      return notices.length==1&&notices[0].getId()==PlaybackService.notificationId()
          &&service!=null&&service.foreground
          &&expected.get().equals(notices[0].getNotification().extras.getParcelable(android.app.Notification.EXTRA_MEDIA_SESSION));
    });}catch(AssertionError failure){
      StringBuilder observed=new StringBuilder();
      for(android.service.notification.StatusBarNotification notice:manager.getActiveNotifications()){
        android.media.session.MediaSession.Token token=notice.getNotification().extras.getParcelable(android.app.Notification.EXTRA_MEDIA_SESSION);
        observed.append(" id=").append(notice.getId()).append(" flags=").append(notice.getNotification().flags).append(" token=").append(token);
      }
      AtomicReference<String> decks=new AtomicReference<>();
      main(()->{
        DjEngine dj=PlaybackService.existingDj();
        if(dj==null){decks.set(" no-dj");return;}
        StringBuilder states=new StringBuilder(" selected=").append(dj.notificationDeck());
        for(int i=0;i<2;i++)states.append(" deck").append(i).append("=")
            .append(dj.decks[i].getPlayWhenReady()).append("/").append(dj.decks[i].isPlaying())
            .append(" state=").append(dj.decks[i].getPlaybackState());
        decks.set(states.toString());
      });
      throw new AssertionError("Expected foreground notification source="+expectedId+" token="+expected.get()+"; observed"+observed+playbackServiceStatus(context)+decks.get(),failure);
    }
    android.media.session.MediaController controller=new android.media.session.MediaController(context,expected.get());
    controller.getTransportControls().pause();
    AtomicBoolean active=new AtomicBoolean();
    await(()->{main(()->active.set(expectedId.isEmpty()?PlaybackService.player().isPlaying():PlaybackService.existingDj().decks[0].isPlaying()||PlaybackService.existingDj().decks[1].isPlaying()));return !active.get();});
    if(!expectedId.isEmpty()){
      main(()->{
        DjEngine dj=PlaybackService.existingDj();
        dj.load(2,dj.decks[expectedId.equals("dj-1")?1:0].getCurrentMediaItem(),0);dj.play(2);
        assertFalse("Private cue cannot resume deck A",dj.decks[0].getPlayWhenReady());
        assertFalse("Private cue cannot resume deck B",dj.decks[1].getPlayWhenReady());
        assertTrue("Private cue is independently playable",dj.decks[2].getPlayWhenReady());dj.pause(2);
      });
    }
    if(expectedId.equals("dj-1")){
      // Deliver a delayed STOP at the registered retired session's real command
      // boundary. Current Pause/Play above and below still use platform transport.
      main(()->{
        try{
          java.lang.reflect.Field field=PlaybackService.class.getDeclaredField("instance");field.setAccessible(true);
          PlaybackService service=(PlaybackService)field.get(null);
          androidx.media3.session.MediaSession retired=null;
          for(androidx.media3.session.MediaSession item:service.getSessions())
            if(item.getId().equals("dj-0"))retired=item;
          assertNotNull("Retired deck session exists",retired);
          Player current=PlaybackService.existingDj().decks[1];current.seekTo(600);
          long beforeStop=current.getCurrentPosition();retired.getPlayer().stop();
          assertEquals("Retired Stop must not reset the current deck",beforeStop,current.getCurrentPosition());
        }catch(ReflectiveOperationException error){throw new AssertionError(error);}
      });
    }
    controller.getTransportControls().play();
    int deck=expectedId.equals("dj-1")?1:0;
    await(()->{main(()->active.set(expectedId.isEmpty()?PlaybackService.player().isPlaying():PlaybackService.existingDj().decks[deck].isPlaying()));return active.get();});
  }

  private static void traceNotificationProvider(PlaybackService service){
    androidx.media3.session.MediaNotification.Provider delegate=
        new androidx.media3.session.DefaultMediaNotificationProvider.Builder(service).setNotificationId(PlaybackService.notificationId()).build();
    androidx.media3.session.MediaNotification.Provider trace=new androidx.media3.session.MediaNotification.Provider(){
      @Override public androidx.media3.session.MediaNotification createNotification(
          androidx.media3.session.MediaSession source,
          com.google.common.collect.ImmutableList<androidx.media3.session.CommandButton> buttons,
          androidx.media3.session.MediaNotification.ActionFactory actions,
          androidx.media3.session.MediaNotification.Provider.Callback callback){
        android.util.Log.i("AMPNotificationFixture","create id="+source.getId()+" token="+source.getPlatformToken()
            +" owner="+PlaybackService.owner()+" selected="+PlaybackService.existingDj().notificationDeck()
            +" ready="+source.getPlayer().getPlayWhenReady()+" state="+source.getPlayer().getPlaybackState());
        return delegate.createNotification(source,buttons,actions,notification->{
          android.util.Log.i("AMPNotificationFixture","callback id="+source.getId()+" token="+source.getPlatformToken());
          callback.onNotificationChanged(notification);
        });
      }
      @Override public boolean handleCustomCommand(androidx.media3.session.MediaSession source,String action,android.os.Bundle extras){
        return delegate.handleCustomCommand(source,action,extras);
      }
    };
    try{
      java.lang.reflect.Method install=androidx.media3.session.MediaSessionService.class.getDeclaredMethod(
          "setMediaNotificationProvider",androidx.media3.session.MediaNotification.Provider.class);
      install.setAccessible(true);install.invoke(service,trace);
    }catch(ReflectiveOperationException error){throw new AssertionError(error);}
  }

  private static boolean playing() {
    AtomicBoolean value = new AtomicBoolean();
    main(() -> value.set(PlaybackService.player() != null && PlaybackService.player().isPlaying()));
    return value.get();
  }

  private static void little(DataOutputStream output, int value, int bytes) throws IOException {
    for (int i = 0; i < bytes; i++) output.writeByte(value >>> (i * 8));
  }

  static File input(Context context) throws Exception {
    File file = new File(context.getCacheDir(), "qa-mixer-settings-input.wav");
    try (DataOutputStream out = new DataOutputStream(new FileOutputStream(file))) {
      out.writeBytes("RIFF");
      little(out, 36 + 192000, 4);
      out.writeBytes("WAVEfmt ");
      little(out, 16, 4);
      little(out, 1, 2);
      little(out, 1, 2);
      little(out, 48000, 4);
      little(out, 96000, 4);
      little(out, 2, 2);
      little(out, 16, 2);
      out.writeBytes("data");
      little(out, 192000, 4);
      // The normal playback path measures loudness: use real generated PCM, not an unmeasurable silent file.
      byte[] pcm = new byte[192000];
      java.nio.ByteBuffer samples = java.nio.ByteBuffer.wrap(pcm).order(java.nio.ByteOrder.LITTLE_ENDIAN);
      for (int i = 0; i < 96000; i++) samples.putShort((short)Math.round(6000 * Math.sin(2 * Math.PI * 220 * i / 48000)));
      out.write(pcm);
    }
    return file;
  }

  @Test(timeout = 45000)
  public void retiredNotificationCannotControlAReplacementService() throws Exception {
    String endpoint=InstrumentationRegistry.getArguments().getString("amp_server","");
    org.junit.Assume.assumeTrue("Disposable native fixture required",!endpoint.isEmpty());
    assertEquals("http://127.0.0.1:28987",endpoint);
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
    android.app.NotificationManager manager=(android.app.NotificationManager)context.getSystemService(Context.NOTIFICATION_SERVICE);
    File source=input(context);AtomicBoolean ready=new AtomicBoolean();
    int retiredId=0;android.media.session.MediaSession.Token retiredToken=null;
    for(int cycle=0;cycle<2;cycle++){
      context.stopService(new Intent(context,PlaybackService.class));
      await(()->{main(()->ready.set(PlaybackService.player()==null));return ready.get();});
      try(ActivityScenario<MainActivity> home=ActivityScenario.launch(MainActivity.class)){
        await(()->{main(()->ready.set(PlaybackService.player()!=null));return ready.get();});
        MediaItem item=new MediaItem.Builder().setMediaId("qa-notification-lifetime-"+cycle).setUri(Uri.fromFile(source)).build();
        main(()->{Player p=PlaybackService.player();p.setMediaItem(item);p.setRepeatMode(Player.REPEAT_MODE_ONE);p.prepare();p.play();});
        await(()->{main(()->ready.set(PlaybackService.player().isPlaying()));return ready.get();});
        assertNotificationTransport(context,"");
        android.service.notification.StatusBarNotification notice=manager.getActiveNotifications()[0];
        android.media.session.MediaSession.Token currentToken=notice.getNotification().extras.getParcelable(android.app.Notification.EXTRA_MEDIA_SESSION);
        if(cycle==0){retiredId=notice.getId();retiredToken=currentToken;}
        else{
          assertNotEquals("A new service must not reuse the retired SystemUI key",retiredId,notice.getId());
          manager.cancel(retiredId);
          new android.media.session.MediaController(context,retiredToken).getTransportControls().stop();
          long before=PlaybackService.ownedOutput().presentedFrames();
          await(()->{main(()->ready.set(PlaybackService.player().isPlaying()&&PlaybackService.ownedOutput().presentedFrames()>before+4800));return ready.get();});
          assertNotificationTransport(context,"");
          new android.media.session.MediaController(context,currentToken).getTransportControls().stop();
          await(()->{main(()->ready.set(PlaybackService.player().getPlaybackState()==Player.STATE_IDLE));return ready.get();});
        }
      }finally{
        context.stopService(new Intent(context,PlaybackService.class));
        await(()->{main(()->ready.set(PlaybackService.player()==null));return ready.get();});
      }
    }
  }

  @Test(timeout = 30000)
  public void aPadCanStartTheSharedMasterBeforeAnyPlayerOrDeckAudio() throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue("Disposable native fixture required", !endpoint.isEmpty());
    assertEquals("http://127.0.0.1:28987", endpoint);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    SharedPreferences prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = prefs.getBoolean("owned-pcm-master-candidate", false);
    context.stopService(new Intent(context, PlaybackService.class));
    AtomicBoolean ready = new AtomicBoolean();
    await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
    assertTrue(prefs.edit().putBoolean("owned-pcm-master-candidate", false).commit());
    File source = input(context);
    ActivityScenario<MainActivity> home = null;
    try {
      home = ActivityScenario.launch(MainActivity.class);
      await(() -> {main(() -> ready.set(PlaybackService.player() != null));return ready.get();});
      main(() -> {
        assertNotNull(PlaybackService.ownedOutput());
        assertFalse("No source has initialized hardware yet", PlaybackService.ownedOutput().ready());
        DjEngine dj = PlaybackService.dj();
        assertEquals(0, PlaybackService.player().getMediaItemCount());
        for (Player deck : dj.decks) assertEquals(0, deck.getMediaItemCount());
        dj.assign(0, 0, source.getAbsolutePath(), "Generated pad-first tone", true);
      });
      await(() -> {main(() -> {
        DjEngine dj = PlaybackService.existingDj();
        if (dj.streams[0][0] == 0) dj.trigger(0, 0);
        ready.set(dj.streams[0][0] != 0);
      });return ready.get();});
      await(() -> PlaybackService.ownedOutput().hasOwnedPcm()
          && PlaybackService.ownedOutput().presentedFrames() > 4800);
      main(() -> {
        assertFalse(PlaybackService.player().getPlayWhenReady());
        for (Player deck : PlaybackService.existingDj().decks) assertFalse(deck.getPlayWhenReady());
        assertFalse("A local pad must not enable phone broadcasting", PlaybackService.phoneSenderAvailable());
        PlaybackService.stopSamplerPads();
        assertFalse(PlaybackService.samplerPadsBusy());
      });
    } finally {
      if (home != null) home.close();
      context.stopService(new Intent(context, PlaybackService.class));
      await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
      assertTrue(prefs.edit().putBoolean("owned-pcm-master-candidate", previous).commit());
      if (source.exists()) assertTrue(source.delete());
    }
  }
  @Test(timeout = 30000)
  public void failedMasterOutputIsReportedWithoutSwitchingToIndependentAudio() throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue("Disposable native fixture required", !endpoint.isEmpty());
    assertEquals("http://127.0.0.1:28987", endpoint);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    SharedPreferences prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = prefs.getBoolean("owned-pcm-master-candidate", false);
    context.stopService(new Intent(context, PlaybackService.class));
    AtomicBoolean ready = new AtomicBoolean();
    await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
    assertTrue(prefs.edit().putBoolean("owned-pcm-master-candidate", true).commit());
    ActivityScenario<MainActivity> home = null;
    try {
      home = ActivityScenario.launch(MainActivity.class);
      await(() -> {main(() -> ready.set(PlaybackService.player() != null));return ready.get();});
      main(() -> {
        OwnedAudioOutput original = PlaybackService.ownedOutput();
        java.util.concurrent.atomic.AtomicInteger attempts = new java.util.concurrent.atomic.AtomicInteger();
        OwnedAudioOutput failed = new OwnedAudioOutput(() -> {
          attempts.incrementAndGet();throw new java.io.IOException("Fixture output unavailable");
        }, () -> {});
        androidx.media3.exoplayer.audio.AudioSink sink = null, cue = null;
        try {
          java.lang.reflect.Field instance = PlaybackService.class.getDeclaredField("instance");
          instance.setAccessible(true);
          PlaybackService service = (PlaybackService)instance.get(null);
          java.lang.reflect.Field output = PlaybackService.class.getDeclaredField("ownedOutput");
          output.setAccessible(true);output.set(service, failed);
          try {
            androidx.media3.exoplayer.DefaultRenderersFactory factory = PlaybackService.renderers(
                context, false, OwnedPcmMixer.Source.DECK_A);
            java.lang.reflect.Method build = factory.getClass().getDeclaredMethod(
                "buildAudioSink", Context.class, boolean.class, boolean.class);
            build.setAccessible(true);
            sink = (androidx.media3.exoplayer.audio.AudioSink)build.invoke(factory, context, false, false);
            assertTrue("A failed master must never become an independent AudioTrack",
                sink instanceof OwnedMediaAudioSink);
            assertEquals("Hardware must initialize through the recoverable PCM callback", 0, attempts.get());
            Format format = new Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW)
                .setSampleRate(48000).setChannelCount(2).setPcmEncoding(C.ENCODING_PCM_16BIT).build();
            sink.configure(format, 0, null);
            java.nio.ByteBuffer pcm = java.nio.ByteBuffer.allocateDirect(1920)
                .order(java.nio.ByteOrder.LITTLE_ENDIAN);
            try {sink.handleBuffer(pcm, 0, 1);fail("Output failure must reach the player");}
            catch (androidx.media3.exoplayer.audio.AudioSink.InitializationException expected) {
              assertNotNull(expected.getCause());
              assertEquals(0, pcm.position());
              assertEquals(1, attempts.get());
            }
            androidx.media3.exoplayer.DefaultRenderersFactory privateFactory = PlaybackService.renderers(
                context, false, OwnedPcmMixer.Source.PRIVATE_CUE);
            java.lang.reflect.Method privateBuild = privateFactory.getClass().getDeclaredMethod(
                "buildAudioSink", Context.class, boolean.class, boolean.class);
            privateBuild.setAccessible(true);
            cue = (androidx.media3.exoplayer.audio.AudioSink)privateBuild.invoke(privateFactory, context, false, false);
            assertFalse("Headphone cue output remains separate", cue instanceof OwnedMediaAudioSink);
            cue.configure(format, 0, null);
            assertEquals("Private cue must not retry or take over the failed master", 1, attempts.get());
          } finally {output.set(service, original);}
        } catch (Exception error) {throw new AssertionError(error);}
        finally {
          if (sink != null) sink.release();
          if (cue != null) cue.release();
          failed.close();
        }
      });
    } finally {
      if (home != null) home.close();
      context.stopService(new Intent(context, PlaybackService.class));
      await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
      assertTrue(prefs.edit().putBoolean("owned-pcm-master-candidate", previous).commit());
    }
  }
  @Test(timeout = 30000)
  public void normalPlaybackHasSharedMasterWithoutEnablingBroadcast() throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue("Disposable native fixture required", !endpoint.isEmpty());
    assertEquals("http://127.0.0.1:28987", endpoint);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    SharedPreferences prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = prefs.getBoolean("owned-pcm-master-candidate", false);
    context.stopService(new Intent(context, PlaybackService.class));
    AtomicBoolean ready = new AtomicBoolean();
    await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
    assertTrue(prefs.edit().putBoolean("owned-pcm-master-candidate", false).commit());
    ActivityScenario<MainActivity> home = null;
    ActivityScenario<SettingsActivity> settings = null;
    try {
      home = ActivityScenario.launch(MainActivity.class);
      await(() -> {main(() -> ready.set(PlaybackService.player() != null));return ready.get();});
      main(() -> {
        assertNotNull("Ordinary playback needs the shared limiter even with casting disabled",
            PlaybackService.ownedOutput());
        assertFalse("Connecting the shared output must not start playback",
            PlaybackService.player().getPlayWhenReady());
        assertFalse("Audio leveling must not opt into phone broadcasting",
            PlaybackService.phoneSenderAvailable());
      });
      settings = ActivityScenario.launch(SettingsActivity.class);
      settings.onActivity(activity -> {
        android.view.View target = activity.findViewById(android.R.id.content)
            .findViewWithTag("playback-loudness-target");
        assertNotNull(target);
        assertTrue("Loudness adjustment must not require live casting", target.isEnabled());
      });
    } finally {
      if (settings != null) {
        // Finish the nested screen before closing the parent scenario. Back-to-back
        // scenario closes can reuse AndroidX's still-finishing EmptyActivity.
        ActivityScenario<SettingsActivity> closing = settings;
        closing.onActivity(activity -> activity.finish());
        await(() -> closing.getState() == androidx.lifecycle.Lifecycle.State.DESTROYED);
        closing.close();
      }
      if (home != null) home.close();
      context.stopService(new Intent(context, PlaybackService.class));
      await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
      assertTrue(prefs.edit().putBoolean("owned-pcm-master-candidate", previous).commit());
    }
  }
  @Test(timeout = 30000)
  public void betaMixerOptInWaitsForStoppedPlaybackAndNeverCutsOverLive() throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue("Isolated fixture argument required", !endpoint.isEmpty());
    assertEquals(
        "Never alter household settings in this fixture", "http://127.0.0.1:28987", endpoint);
    assertEquals("full", BuildConfig.EDITION);
    assertTrue(android.os.Build.VERSION.SDK_INT >= 30);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    SharedPreferences prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = prefs.getBoolean("owned-pcm-master-candidate", false);
    prefs.edit().putBoolean("owned-pcm-master-candidate", false).commit();
    File source = input(context);
    ActivityScenario<MainActivity> home = null;
    ActivityScenario<SettingsActivity> settings = null;
    try {
      home = ActivityScenario.launch(MainActivity.class);
      AtomicBoolean ready = new AtomicBoolean();
      await(
          () -> {
            main(() -> ready.set(PlaybackService.player() != null));
            return ready.get();
          });
      main(
          () -> {
            Player player = PlaybackService.player();
            player.setMediaItem(
                new MediaItem.Builder()
                    .setMediaId("qa-mixer-settings-input")
                    .setUri(Uri.fromFile(source))
                    .build());
            player.setRepeatMode(Player.REPEAT_MODE_ONE);
            player.prepare();
            player.play();
          });
      await(OwnedMixerSettingsDeviceTest::playing);
      settings = ActivityScenario.launch(SettingsActivity.class);
      settings.onActivity(
          activity -> {
            CheckBox toggle =
                activity.findViewById(android.R.id.content).findViewWithTag("new-mixer-beta");
            assertNotNull(toggle);
            assertFalse(toggle.isEnabled());
            toggle.setChecked(true);
            assertFalse(prefs.getBoolean("owned-pcm-master-candidate", false));
          });
      main(() -> PlaybackService.player().pause());
      ActivityScenario<SettingsActivity> current = settings;
      AtomicBoolean enabled = new AtomicBoolean();
      await(
          () -> {
            current.onActivity(
                activity -> {
                  CheckBox toggle =
                      activity.findViewById(android.R.id.content).findViewWithTag("new-mixer-beta");
                  enabled.set(toggle.isEnabled());
                });
            return enabled.get();
          });
      Player original = PlaybackService.player();
      OwnedAudioOutput originalOutput = PlaybackService.ownedOutput();
      settings.onActivity(
          activity -> {
            CheckBox toggle =
                activity.findViewById(android.R.id.content).findViewWithTag("new-mixer-beta");
            toggle.setChecked(true);
            assertTrue(prefs.getBoolean("owned-pcm-master-candidate", false));
            assertSame("No live service recreation", original, PlaybackService.player());
            assertSame("No mixer replacement", originalOutput, PlaybackService.ownedOutput());
          });
      settings.close();
      settings = null;
      home.close();
      home = null;
      context.stopService(new Intent(context, PlaybackService.class));
      await(
          () -> {
            main(() -> ready.set(PlaybackService.player() == null));
            return ready.get();
          });
      home = ActivityScenario.launch(MainActivity.class);
      await(
          () -> {
            main(() -> ready.set(PlaybackService.player() != null));
            return ready.get();
          });
      main(
          () -> {
            assertNotSame(
                "Next service receives the saved setting", original, PlaybackService.player());
            assertNotNull(
                "Next service owns the opted-in master output", PlaybackService.ownedOutput());
          });
      main(
          () -> {
            PlaybackService.player().pause();
            DjEngine dj = PlaybackService.dj();
            dj.pauseAll();
            dj.assign(0, 0, source.getAbsolutePath(), "Generated one-shot", false);
          });
      await(
          () -> {
            main(
                () -> {
                  DjEngine dj = PlaybackService.existingDj();
                  if (dj.streams[0][0] == 0) dj.trigger(0, 0);
                  ready.set(dj.streams[0][0] != 0);
                });
            return ready.get();
          });
      main(
          () ->
              assertTrue(
                  "A playing pad must block mixer changes", PlaybackService.mixerSettingsBusy()));
      await(
          () -> {
            main(() -> ready.set(!PlaybackService.existingDj().samplesActive()));
            return ready.get();
          });
      main(
          () -> {
            DjEngine dj = PlaybackService.existingDj();
            assertTrue("Completed pad retains its historical control ID", dj.streams[0][0] != 0);
            assertFalse(
                "A naturally completed one-shot must release the mixer gate",
                PlaybackService.mixerSettingsBusy());
            Player cue = dj.decks[2];
            cue.setMediaItem(MediaItem.fromUri(Uri.fromFile(source)));
            cue.prepare();
            cue.play();
            assertTrue(
                "Private cue playback still blocks changing the output",
                PlaybackService.mixerSettingsBusy());
            cue.pause();
          });
    } finally {
      main(
          () -> {
            Player player = PlaybackService.player();
            if (player != null) {
              player.pause();
              player.stop();
            }
          });
      if (settings != null) settings.close();
      if (home != null) home.close();
      context.stopService(new Intent(context, PlaybackService.class));
      prefs.edit().putBoolean("owned-pcm-master-candidate", previous).commit();
      if (source.exists()) assertTrue("Generated input must be removed", source.delete());
    }
  }

  @Test(timeout = 30000)
  public void sharedPadRecoveryStopsOnlyLoopedPadsAndKeepsDeckAndPrivateCueGates()
      throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue("Isolated fixture argument required", !endpoint.isEmpty());
    assertEquals("http://127.0.0.1:28987", endpoint);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    context.stopService(new Intent(context, PlaybackService.class));
    AtomicBoolean retired = new AtomicBoolean();
    await(
        () -> {
          main(() -> retired.set(PlaybackService.player() == null));
          return retired.get();
        });
    SharedPreferences prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = prefs.getBoolean("owned-pcm-master-candidate", false);
    prefs.edit().putBoolean("owned-pcm-master-candidate", false).commit();
    File source = input(context);
    ActivityScenario<MainActivity> home = null;
    ActivityScenario<SettingsActivity> settings = null;
    AtomicBoolean ready = new AtomicBoolean();
    try {
      home = ActivityScenario.launch(MainActivity.class);
      await(
          () -> {
            main(() -> ready.set(PlaybackService.player() != null));
            return ready.get();
          });
      main(
          () -> {
            assertNotNull("Pads share the limited master even when casting is disabled", PlaybackService.ownedOutput());
            PlaybackService.player().pause();
            DjEngine dj = PlaybackService.dj();
            dj.pauseAll();
            dj.assign(0, 0, source.getAbsolutePath(), "Generated loop", true);
          });
      await(
          () -> {
            main(
                () -> {
                  DjEngine dj = PlaybackService.existingDj();
                  if (dj.streams[0][0] == 0) dj.trigger(0, 0);
                  ready.set(dj.streams[0][0] != 0);
                });
            return ready.get();
          });
      main(
          () -> {
            DjEngine dj = PlaybackService.existingDj();
            for (int deck : new int[] {0, 2}) {
              dj.decks[deck].setMediaItem(
                  new MediaItem.Builder()
                      .setMediaId("qa-preserved-" + deck)
                      .setUri(Uri.fromFile(source))
                      .build());
              dj.decks[deck].prepare();
              dj.decks[deck].play();
            }
            assertTrue(PlaybackService.samplerPadsBusy());
            assertTrue(PlaybackService.mixerSettingsBusy());
          });
      settings = ActivityScenario.launch(SettingsActivity.class);
      settings.onActivity(
          activity -> {
            android.widget.Button stop =
                activity.findViewById(android.R.id.content).findViewWithTag("mixer-stop-pads");
            assertNotNull("Recovery stays accessible beside the disabled setting", stop);
            assertTrue(stop.isEnabled());
            assertTrue(stop.performClick());
            DjEngine dj = PlaybackService.existingDj();
            for (int[] side : dj.streams) for (int id : side) assertEquals(0, id);
            assertFalse(PlaybackService.samplerPadsBusy());
            assertTrue("Playing deck is unchanged", dj.decks[0].getPlayWhenReady());
            assertTrue("Private cue is unchanged", dj.decks[2].getPlayWhenReady());
            assertEquals("qa-preserved-0", dj.decks[0].getCurrentMediaItem().mediaId);
            assertEquals("qa-preserved-2", dj.decks[2].getCurrentMediaItem().mediaId);
            assertEquals("dj", PlaybackService.owner());
            assertFalse(PlaybackService.phoneSending());
            assertTrue(
                "Pads-only recovery must not clear other active gates",
                PlaybackService.mixerSettingsBusy());
            CheckBox toggle =
                activity.findViewById(android.R.id.content).findViewWithTag("new-mixer-beta");
            assertFalse(toggle.isEnabled());
          });
    } finally {
      main(
          () -> {
            DjEngine dj = PlaybackService.existingDj();
            if (dj != null) dj.pauseAll();
            Player player = PlaybackService.player();
            if (player != null) {
              player.pause();
              player.stop();
            }
          });
      if (settings != null) settings.close();
      if (home != null) home.close();
      context.stopService(new Intent(context, PlaybackService.class));
      prefs.edit().putBoolean("owned-pcm-master-candidate", previous).commit();
      if (source.exists()) assertTrue(source.delete());
    }
  }

  @Test(timeout = 90000)
  public void playerDjFocusHandoffsKeepTheSharedHardwareClockMoving() throws Exception {
    String endpoint = InstrumentationRegistry.getArguments().getString("amp_server", "");
    org.junit.Assume.assumeTrue("Disposable native fixture required", !endpoint.isEmpty());
    assertEquals("http://127.0.0.1:28987", endpoint);
    Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
    SharedPreferences prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    boolean previous = prefs.getBoolean("owned-pcm-master-candidate", false);
    context.stopService(new Intent(context, PlaybackService.class));
    AtomicBoolean ready = new AtomicBoolean();
    await(() -> {main(() -> ready.set(PlaybackService.player() == null));return ready.get();});
    prefs.edit().putBoolean("owned-pcm-master-candidate", true).commit();
    if(android.os.Build.VERSION.SDK_INT>=33)
      InstrumentationRegistry.getInstrumentation().getUiAutomation().grantRuntimePermission(
          context.getPackageName(),android.Manifest.permission.POST_NOTIFICATIONS);
    File source = input(context);
    ActivityScenario<MainActivity> home = null;
    try {
      home = ActivityScenario.launch(MainActivity.class);
      await(() -> {main(() -> ready.set(PlaybackService.player() != null));return ready.get();});
      assertNotNull(PlaybackService.ownedOutput());
      main(()->{
        PlaybackService.dj();
        try{
          java.lang.reflect.Field owner=PlaybackService.class.getDeclaredField("instance");owner.setAccessible(true);
          PlaybackService service=(PlaybackService)owner.get(null);
          traceNotificationProvider(service);
          for(androidx.media3.session.MediaSession transport:service.getSessions())
            assertFalse("Private cue must not publish a platform transport",transport.getId().equals("dj-2")||transport.getId().equals("dj-3"));
        }catch(ReflectiveOperationException error){throw new AssertionError(error);}
      });
      main(() -> PlaybackService.player().addListener(new Player.Listener() {
        @Override public void onPlaybackStateChanged(int state) {
          if(state==Player.STATE_IDLE)android.util.Log.w("AMPMixerFixture","Focus fixture Player became idle",new Throwable("Player stop origin"));
        }
      }));
      MediaItem playerItem = new MediaItem.Builder().setMediaId("qa-focus-player").setUri(Uri.fromFile(source)).build();
      MediaItem djItem = new MediaItem.Builder().setMediaId("qa-focus-dj").setUri(Uri.fromFile(source)).build();
      for (int cycle = 0; cycle < 3; cycle++) {
        main(() -> {Player player = PlaybackService.player();player.setMediaItem(playerItem);player.setRepeatMode(Player.REPEAT_MODE_ONE);player.prepare();player.play();});
        await(() -> {main(() -> ready.set(PlaybackService.player().isPlaying() && PlaybackService.player().getCurrentPosition() > 200));return ready.get();});
        assertNotificationTransport(context, "");
        long playerFrames = PlaybackService.ownedOutput().presentedFrames();
        main(() -> {
          DjEngine dj=PlaybackService.dj();
          for(int cue:new int[]{2,3}){dj.decks[cue].setMediaItem(djItem);dj.decks[cue].clearMediaItems();}
        });
        await(() -> {main(() -> ready.set(PlaybackService.player().isPlaying()
            && PlaybackService.ownedOutput().presentedFrames()>playerFrames+9600));return ready.get();});
        main(() -> {DjEngine dj = PlaybackService.dj();dj.queue(java.util.Collections.singletonList(djItem));dj.auto(true);});
        await(() -> {main(() -> {DjEngine dj = PlaybackService.existingDj();assertNull(dj.decks[0].getPlayerError());ready.set("dj".equals(PlaybackService.owner()) && dj.decks[0].isPlaying() && dj.decks[0].getCurrentPosition() > 500 && PlaybackService.ownedOutput().presentedFrames() > playerFrames + 9600);});return ready.get();});
        main(()->{DjEngine dj=PlaybackService.existingDj();dj.auto(false);dj.decks[0].setRepeatMode(Player.REPEAT_MODE_ONE);dj.setFader(.6f);});
        assertNotificationTransport(context, "dj-0");
        main(()->{
          DjEngine dj=PlaybackService.existingDj();
          dj.decks[0].setRepeatMode(Player.REPEAT_MODE_ONE);
          dj.load(1,djItem,0);dj.decks[1].setRepeatMode(Player.REPEAT_MODE_ONE);dj.play(1);dj.setFader(.6f);
        });
        await(()->{main(()->ready.set(PlaybackService.existingDj().decks[0].isPlaying()&&PlaybackService.existingDj().decks[1].isPlaying()));return ready.get();});
        assertNotificationTransport(context,"dj-1");
        await(()->{main(()->ready.set(PlaybackService.existingDj().decks[0].isPlaying()&&PlaybackService.existingDj().decks[1].isPlaying()));return ready.get();});
        main(()->{DjEngine dj=PlaybackService.existingDj();dj.setFader(1);dj.pause(0);});
        assertNotificationTransport(context,"dj-1");
        main(()->assertFalse("Notification resume must not restart the outgoing deck",PlaybackService.existingDj().decks[0].getPlayWhenReady()));
        long djFrames = PlaybackService.ownedOutput().presentedFrames();
        main(PlaybackService::switchToPlayer);
        await(() -> {main(() -> {Player player = PlaybackService.player();assertNull(player.getPlayerError());ready.set("player".equals(PlaybackService.owner()) && player.isPlaying() && PlaybackService.ownedOutput().presentedFrames() > djFrames + 9600);});return ready.get();});
      }
      assertNotificationTransport(context, "");
      android.media.AudioManager manager = (android.media.AudioManager)context.getSystemService(Context.AUDIO_SERVICE);
      android.media.AudioFocusRequest external = new android.media.AudioFocusRequest.Builder(android.media.AudioManager.AUDIOFOCUS_GAIN_TRANSIENT).setAudioAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).build()).setOnAudioFocusChangeListener(change -> {}).build();
      try {
        main(() -> assertEquals(android.media.AudioManager.AUDIOFOCUS_REQUEST_GRANTED,manager.requestAudioFocus(external)));
        await(() -> {main(() -> ready.set(!PlaybackService.player().isPlaying() && !PlaybackService.ownedOutput().hasOwnedPcm()));return ready.get();});
      } finally {main(() -> manager.abandonAudioFocusRequest(external));}
    } finally {
      main(() -> {if(PlaybackService.existingDj()!=null)PlaybackService.existingDj().pauseForPlayer();if(PlaybackService.player()!=null){PlaybackService.player().stop();PlaybackService.player().clearMediaItems();}});
      if(home!=null)home.close();
      context.stopService(new Intent(context, PlaybackService.class));
      prefs.edit().putBoolean("owned-pcm-master-candidate", previous).commit();
    }
  }
}
