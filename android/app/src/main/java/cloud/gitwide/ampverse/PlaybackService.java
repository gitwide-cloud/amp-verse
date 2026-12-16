package cloud.gitwide.ampverse;

import android.app.PendingIntent;
import android.content.Intent;
import android.content.SharedPreferences;
import androidx.media3.common.AudioAttributes;
import androidx.media3.common.C;
import androidx.media3.common.Player;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.session.MediaSession;
import androidx.media3.session.MediaSessionService;

/** Playback and platform notification/lock-screen controls outlive the activity. */
@androidx.annotation.OptIn(markerClass = androidx.media3.common.util.UnstableApi.class)
public final class PlaybackService extends MediaSessionService {
    private MediaSession session;
    // One room output has one notification per service lifetime. Reusing a
    // retired key lets delayed SystemUI dismissal stop a newly bound session.
    private static final java.util.concurrent.atomic.AtomicInteger NOTIFICATION_IDS=
        new java.util.concurrent.atomic.AtomicInteger(1001+(int)((System.nanoTime()/1_000_000L)&0x3fff_ffffL));
    private final int playbackNotificationId=NOTIFICATION_IDS.getAndIncrement();
    static int notificationId(){PlaybackService current=instance;return current==null?0:current.playbackNotificationId;}
    @Override public void onUpdateNotification(MediaSession changed,boolean startInForegroundRequired){
        // Private cue transports never own the room's notification. Filter by source
        // ownership before Media3 queues its asynchronous controller/provider work.
        String id=changed.getId();
        if(id.equals("dj-2")||id.equals("dj-3"))return;
        if(djOwner?changed==session:changed!=session)return;
        if(djOwner&&dj!=null){
            if(dj.notificationTransportBatch())return;
            String selected="dj-"+dj.notificationDeck();
            if(!changed.getId().equals(selected))return;
        }
        notificationForegroundRequired=startInForegroundRequired;
        notificationGate.request();
    }
    private void publishNotification(){
        if(instance!=this||session==null)return;
        MediaSession changed=session;
        if(djOwner&&dj!=null){
            if(dj.notificationTransportBatch())return;
            String selected="dj-"+dj.notificationDeck();
            changed=null;
            for(MediaSession candidate:getSessions())if(candidate.getId().equals(selected)){changed=candidate;break;}
            if(changed==null)return;
        }
        Player source=changed.getPlayer();
        if(source.getMediaItemCount()==0||source.getPlaybackState()==Player.STATE_IDLE){
            // Media3's default manager removes the service notification for an empty
            // session. An unprepared cue must not remove a different live transport.
            for(MediaSession peer:getSessions()){
                Player other=peer.getPlayer();int state=other.getPlaybackState();
                if(peer!=changed&&other.getPlayWhenReady()
                    &&(state==Player.STATE_READY||state==Player.STATE_BUFFERING))return;
            }
        }
        super.onUpdateNotification(changed,notificationForegroundRequired||notificationNeedsForeground(changed));
    }
    private static boolean notificationNeedsForeground(MediaSession source){
        Player player=source.getPlayer();int state=player.getPlaybackState();
        return player.getPlayWhenReady()&&(state==Player.STATE_READY||state==Player.STATE_BUFFERING);
    }
    private static volatile PlaybackService instance;
    private DjEngine dj;
    private volatile OwnedAudioOutput ownedOutput;
    private LoudnessProbeQueue loudnessProbes;
    StationMediaSourceFactory playbackSources(){return new StationMediaSourceFactory(this,loudnessProbes);}
    private volatile PhoneMasterBroadcast phoneBroadcast;
    private PhoneAudioStream phoneAudioStream;
    private Runnable receiverReady;
    private PhoneRemoteServer phoneRemote;private volatile long phoneRemoteVersion;
    private volatile long phoneRemoteIntent;
    static long phoneControlIntent(){PlaybackService current=instance;return current==null?-1:current.phoneRemoteIntent;}
    static void phoneControlChanged(){PlaybackService current=instance;if(current!=null){current.phoneRemoteIntent++;phoneStateChanged();}}
    static void phoneStateChanged(){PlaybackService current=instance;if(current!=null&&current.phoneRemote!=null)current.phoneRemote.changed();LiveJoinPanel.playbackChanged();}
    private final PhoneRemotePolicy phoneRemotePolicy=new PhoneRemotePolicy();
    static boolean phoneRemoteEnabled(){return instance!=null&&instance.phoneRemote!=null;}
    static boolean phoneRemoteAllowed(){return instance!=null&&instance.phoneRemotePolicy.allowed();}
    static boolean phoneRemoteHasPassword(){return instance!=null&&!instance.phoneRemotePolicy.password().isEmpty();}
    static String phoneRemoteControl(boolean enabled,String password){
        PlaybackService service=instance;if(service==null)return "Open Player first; phone playback service is not ready.";
        try{service.phoneRemotePolicy.configure(enabled,password);}catch(IllegalArgumentException invalid){return invalid.getMessage();}
        String failure=service.reconcilePhoneRemote();if(failure!=null)return failure;
        if(!enabled)return "Phone remote controls are disabled; broadcasting and local playback were kept.";
        return service.phoneRemote==null?"Phone remote settings saved. Controls become available while this phone shares music.":service.phoneRemotePolicy.password().isEmpty()?"Live phone source controls are available on this LAN without a password.":"Live phone source controls are available on this LAN with the local password.";
    }
    private String reconcilePhoneRemote(){
        final long version=++phoneRemoteVersion;if(phoneRemote!=null){phoneRemote.close();phoneRemote=null;}
        if(!phoneRemotePolicy.shouldRun())return null;
        try{phoneRemote=new PhoneRemoteServer(java.net.InetAddress.getByName("0.0.0.0"),8790,18790,android.os.Build.MODEL,phoneRemotePolicy.password(),new PhoneRemotePlayback(this,()->instance==this&&phoneRemoteVersion==version&&phoneRemotePolicy.shouldRun()),remoteSourceId());return null;}catch(Exception unavailable){return "Live source remote controls could not start. Another service may be using the control port; broadcasting was kept.";}
    }
    private void phoneBroadcastAvailability(boolean onAir){if(instance!=this)return;if(phoneRemotePolicy.onAir(onAir))reconcilePhoneRemote();if(onAir&&receiverReady!=null){Runnable ready=receiverReady;receiverReady=null;ready.run();}}
    private volatile boolean phoneSourceAllowed;
    private volatile long phoneSourceVersion;
    private volatile String phoneTargetBase="";
    static OwnedAudioOutput ownedOutput(){return instance==null?null:instance.ownedOutput;}
    static androidx.media3.common.MediaItem liveJoinSong(){
        PlaybackService service=instance;
        if(service==null)return null;
        if(!service.djOwner){
            Player player=player();
            if(player==null||!player.getPlayWhenReady()||player.getPlaybackState()==Player.STATE_ENDED)return null;
            androidx.media3.common.MediaItem song=player.getCurrentMediaItem();
            return ampReceiver(song)?null:song;
        }
        DjEngine dj=service.dj;
        if(dj==null)return null;
        int deck=dj.fader<.5f?0:1;
        if(!dj.decks[deck].isPlaying())deck=1-deck;
        return dj.decks[deck].isPlaying()?dj.decks[deck].getCurrentMediaItem():null;
    }
    static boolean mixerSettingsBusy(){
        PlaybackService service=instance;if(service==null)return false;
        if(service.phoneBroadcast!=null&&service.phoneBroadcast.active())return true;
        Player player=service.session==null?null:service.session.getPlayer();
        return (player!=null&&(player.getPlayWhenReady()||player.isPlaying()))||(service.dj!=null&&service.dj.mixerSettingsBusy());
    }
    static boolean samplerPadsBusy(){DjEngine current=existingDj();return current!=null&&current.samplerPadsBusy();}
    static void stopSamplerPads(){DjEngine current=existingDj();if(current!=null)current.stopSamplerPads();}
    static boolean phoneSending(){return instance!=null&&instance.phoneBroadcast!=null&&instance.phoneBroadcast.active();}
    static String phoneBroadcastStatus(){if(android.os.Build.VERSION.SDK_INT<30)return "Phone master sending requires Android 11 or newer; station listening stays available.";return instance==null||instance.phoneBroadcast==null?"Phone master sending is not enabled in this build":instance.phoneBroadcast.status();}
    static boolean phoneSenderAvailable(){return instance!=null&&instance.phoneBroadcast!=null&&instance.ownedOutput!=null&&phoneEncoderAvailable();}
    private static boolean phoneEncoderAvailable(){if(android.os.Build.VERSION.SDK_INT<30)return false;try{Class.forName("cloud.gitwide.ampverse.FullPhoneMp3Encoder",false,PlaybackService.class.getClassLoader());return true;}catch(ClassNotFoundException unavailable){return false;}}
    static void stopPhoneBroadcast(){if(instance!=null){instance.receiverReady=null;if(instance.phoneBroadcast!=null)instance.phoneBroadcast.stop();if(instance.phoneAudioStream!=null){instance.phoneAudioStream.close();instance.phoneAudioStream=null;}}}
    static void stopPhoneSpeakerStream(String url){
        PlaybackService service=instance;
        if(service!=null&&service.phoneAudioStream!=null&&service.phoneAudioStream.removeOutput(url)){
            stopPhoneBroadcast();
        }
    }
    static boolean phoneSpeakerOutputActive(String url){
        PlaybackService service=instance;
        return service!=null&&service.phoneAudioStream!=null&&service.phoneAudioStream.hasOutput(url);
    }
    static String castToAmpSpeakers(CastClient selected,boolean pairedReceiver,java.util.function.Consumer<String> feedback){
        PlaybackService service=instance;if(service==null)return "Open Player or DJ first.";
        if(phoneSending())return "Stop this phone's current cast before choosing another receiver.";
        service.receiverReady=pairedReceiver?()->feedback.accept("Phone audio sent to AMP Verse receiver"):
            ()->{Thread output=new Thread(()->{try{if(instance!=service||!phoneSending())return;selected.status();if(instance!=service||!phoneSending())return;selected.post("/api/output/start",null);feedback.accept("Phone audio sent to AMP Verse receiver");}catch(Exception error){feedback.accept("Phone broadcast is live, but receiver speakers could not start: "+error.getMessage());}},"phone-receiver-speakers");output.setDaemon(true);output.start();};
        String result=startPhoneBroadcast(selected,pairedReceiver);if(!result.startsWith("Preparing"))service.receiverReady=null;return result;
    }
    static String startPhoneSpeakerStream(String address)throws java.io.IOException{
        return phoneSpeakerStream(address).openOutput(address);
    }
    private static PhoneAudioStream phoneSpeakerStream(String address)throws java.io.IOException{
        PlaybackService service=instance;
        if(!phoneSenderAvailable())throw new java.io.IOException("Enable the phone mixer in Audio settings before casting your mix.");
        if(service.phoneBroadcast.active()){
            if(service.phoneAudioStream!=null)return service.phoneAudioStream;
            throw new java.io.IOException("Stop the current cast before choosing another output.");
        }
        service.phoneTargetBase="";service.notePhoneSource();
        if(!service.phoneSourceAllowed)throw new java.io.IOException("Choose music in Player or DJ before casting this phone's mix.");
        if(!service.ownedOutput.hasOwnedPcm())throw new java.io.IOException("Press Play, then choose your speaker.");
        PhoneAudioStream stream=new PhoneAudioStream(java.net.InetAddress.getByName(address));
        try{
            service.phoneBroadcast.start(new PhoneLiveSession(PhoneAudioStream.IDENTITY,stream),
                    ()->instance==service&&service.phoneSourceAllowed&&service.ownedOutput.hasOwnedPcm(),
                    ()->instance==service&&service.phoneSourceAllowed&&service.ownedOutput.ready());
            service.phoneAudioStream=stream;
            return stream;
        }catch(java.io.IOException|RuntimeException error){stream.close();throw error;}
    }
    static String startPairedAmpOutput(CastClient selected,String address,java.util.function.Consumer<String> feedback){
        PlaybackService service=instance;
        if(service==null)return "Open Player or DJ first.";
        String[] status={"Verifying this AMP receiver…"};
        selected.withLiveAuthorization((base,password,server,station,library)->{
            try{
                if(service.feedsAmpReceiver(base))throw new java.io.IOException("Choose audio that is not playing from this receiver.");
                PhoneLiveSession.Identity peer=new PhoneLiveSession.Identity(server,station,library);
                PhoneLiveSession target=new PhoneLiveSession(peer,new PhoneLiveHttpTransport(base,peer));
                PhoneAudioStream stream=phoneSpeakerStream(address);
                stream.openRemote(base,target,feedback,()->service.handler.post(()->{
                    if(instance==service&&service.phoneAudioStream==stream&&stream.idle())stopPhoneBroadcast();
                }));
            }catch(java.io.IOException error){
                status[0]=error.getMessage();
                if(service.phoneAudioStream!=null&&service.phoneAudioStream.idle())stopPhoneBroadcast();
            }
        });
        return status[0];
    }
    static boolean phoneAmpOutputActive(String base){
        PlaybackService service=instance;
        return service!=null&&service.phoneAudioStream!=null&&service.phoneAudioStream.hasRemote(base);
    }
    static void stopPairedAmpOutput(String base){
        PlaybackService service=instance;
        if(service!=null&&service.phoneAudioStream!=null&&service.phoneAudioStream.removeRemote(base))stopPhoneBroadcast();
    }
    static void phoneSourceChanged(){if(instance!=null)instance.notePhoneSource();}
    private boolean feedsAmpReceiver(String base){
        if(djOwner)return dj!=null&&(readsFrom(dj.decks[0].getCurrentMediaItem(),base)||readsFrom(dj.decks[1].getCurrentMediaItem(),base));
        return session!=null&&readsFrom(session.getPlayer().getCurrentMediaItem(),base);
    }
    private static boolean readsFrom(androidx.media3.common.MediaItem item,String base){
        return item!=null&&item.localConfiguration!=null&&PhoneSourceIdentity.receiver(item.localConfiguration.uri.toString(),base);
    }
    private static boolean ampReceiver(androidx.media3.common.MediaItem item){
        if(item!=null&&item.mediaId.startsWith("amp-join-"))return true;
        PlaybackService service=instance;
        if(readsFrom(item,service==null?"":service.phoneTargetBase))return true;
        return service!=null&&service.phoneAudioStream!=null&&item!=null&&item.localConfiguration!=null&&
                service.phoneAudioStream.receivesRemote(item.localConfiguration.uri.toString());
    }
    private void notePhoneSource(){
        phoneSourceVersion++;phoneRemoteIntent++;phoneStateChanged();
        boolean allowed=djOwner?(dj!=null&&!ampReceiver(dj.decks[0].getCurrentMediaItem())&&!ampReceiver(dj.decks[1].getCurrentMediaItem())):session!=null&&!ampReceiver(session.getPlayer().getCurrentMediaItem());
        phoneSourceAllowed=allowed;if(!allowed&&phoneBroadcast!=null)phoneBroadcast.stop();
    }
    static String startPhoneBroadcast(CastClient selected){
        return startPhoneBroadcast(selected,false);
    }
    private static String startPhoneBroadcast(CastClient selected,boolean pairedReceiver){
        PlaybackService service=instance;
        if(service==null||service.phoneBroadcast==null||!service.ownedOutput.ready()||!phoneEncoderAvailable())return "Phone master sending needs the qualified Full audio path; current playback is unchanged.";
        if(service.phoneBroadcast.active())return "Stop the current phone sender before choosing another source.";
        service.notePhoneSource();
        if(!service.phoneSourceAllowed)return "This phone is receiving an AMP station. Choose a local Player or DJ source before sending; playback is unchanged.";
        boolean loaded=service.djOwner?service.dj!=null&&(service.dj.active(0)||service.dj.active(1)||service.dj.samplesActive()):service.session!=null&&service.session.getPlayer().getPlayWhenReady()&&service.session.getPlayer().getPlaybackState()==Player.STATE_READY&&service.session.getPlayer().getPlayerError()==null;
        if(!loaded||!service.ownedOutput.hasOwnedPcm())return "Start this phone’s Player, DJ mix or pad, then send it after audio begins.";
        final String[] result={"Preparing this phone’s master broadcast"};
        selected.withLiveAuthorization((base,password,server,station,library)->{
            try{service.phoneTargetBase=base;service.notePhoneSource();if(!service.phoneSourceAllowed){result[0]="This phone is receiving the selected AMP station. Choose local Player music or DJ before sending; playback is unchanged.";return;}PhoneLiveSession.Identity identity=new PhoneLiveSession.Identity(server,station,library);PhoneLiveSession live=new PhoneLiveSession(identity,pairedReceiver?new PhoneLiveHttpTransport(base,identity):new PhoneLiveHttpTransport(base,password,identity));final long version=service.phoneSourceVersion;
                service.phoneBroadcast.start(live,()->instance==service&&service.phoneSourceAllowed&&service.phoneSourceVersion==version&&service.ownedOutput.hasOwnedPcm(),()->instance==service&&service.phoneSourceAllowed&&service.ownedOutput.ready());
            }catch(Exception unavailable){result[0]="Phone broadcast could not start. Verify the selected host and stop any existing phone sender; playback is unchanged.";}
        });return result[0];
    }
    static void suppressOwnedOutput(boolean suppressed){OwnedAudioOutput output=ownedOutput();if(output!=null)output.suppress(suppressed);if(suppressed)stopPhoneBroadcast();}
    private boolean djOwner;
    static Player player(){return instance==null||instance.session==null?null:instance.session.getPlayer();}
    static DjEngine existingDj(){return instance==null?null:instance.dj;}
    static boolean djOwnsOutput(DjEngine source){return instance!=null&&instance.dj==source&&instance.djOwner;}
    static void pauseForLab(){if(instance!=null){instance.claimPlayer();if(instance.dj!=null)instance.dj.pauseForPlayer();if(instance.session!=null)instance.session.getPlayer().pause();}}
    private Runnable radioRetry;
    private int radioAttempts;
    private long bufferingSince,lastLiveCatchup,hlsAttemptSince;
    private String hlsAttemptUri="";
    private boolean hlsReady;
    private final android.os.Handler handler=new android.os.Handler(android.os.Looper.getMainLooper());
    private boolean notificationForegroundRequired;
    private final PlaybackNotificationGate notificationGate=new PlaybackNotificationGate(
        new PlaybackNotificationGate.Scheduler(){
            public long now(){return android.os.SystemClock.uptimeMillis();}
            public void post(Runnable task,long delayMs){handler.postDelayed(task,delayMs);}
            public void remove(Runnable task){handler.removeCallbacks(task);}
        },this::publishNotification);
    static void claimDj(){if(instance!=null){instance.djOwner=true;instance.notePhoneSource();suppressOwnedOutput(false);if(instance.ownedOutput!=null)instance.ownedOutput.mixer.owner(OwnedPcmMixer.Owner.DJ);if(instance.session!=null)instance.session.getPlayer().pause();}}
    static void claimDjForScratch(Runnable afterPause){
        PlaybackService service=instance;
        if(service==null||service.session==null){afterPause.run();return;}
        service.djOwner=true;service.notePhoneSource();suppressOwnedOutput(false);if(service.ownedOutput!=null)service.ownedOutput.mixer.owner(OwnedPcmMixer.Owner.DJ);Player player=service.session.getPlayer();player.pause();
        if(player instanceof ExoPlayer) ((ExoPlayer)player).createMessage((type,payload)->service.handler.post(afterPause)).send();
        else service.handler.post(afterPause);
    }
    private void claimPlayer(){suppressOwnedOutput(false);if(ownedOutput!=null)ownedOutput.mixer.owner(OwnedPcmMixer.Owner.PLAYER);if(djOwner){djOwner=false;if(dj!=null)dj.pauseForPlayer();}notePhoneSource();}
    static void switchToPlayer(){if(instance!=null)instance.adoptDjPlaylist();}
    static boolean djNotificationCurrent(int deck){
        PlaybackService service=instance;
        return service!=null&&service.djOwner&&service.dj!=null&&service.dj.notificationDeck()==deck;
    }
    static void djNotificationChanged(){
        PlaybackService service=instance;if(service==null||!service.djOwner||service.dj==null)return;
        String selected="dj-"+service.dj.notificationDeck();
        for(MediaSession candidate:service.getSessions())if(candidate.getId().equals(selected)){service.onUpdateNotification(candidate,notificationNeedsForeground(candidate));return;}
    }
    static String owner(){return instance!=null&&instance.djOwner?"dj":"player";}
    private void adoptDjPlaylist(){
        if(!djOwner||dj==null||session==null)return;
        java.util.List<androidx.media3.common.MediaItem> queue=dj.playerQueue();
        long position=dj.playerPosition();
        if(queue.isEmpty()){claimPlayer();return;}
        boolean repeat=dj.playerRepeats();claimPlayer();
        Player player=session.getPlayer();player.setRepeatMode(repeat?Player.REPEAT_MODE_ALL:Player.REPEAT_MODE_OFF);player.setShuffleModeEnabled(false);player.setMediaItems(queue,0,position);player.prepare();player.play();
    }
    private final Runnable fades=new Runnable(){public void run(){
        if(session!=null&&!djOwner){Player p=session.getPlayer();long duration=p.getDuration(),at=p.getCurrentPosition();
            androidx.media3.common.MediaItem item=p.getCurrentMediaItem();
            boolean radio=item!=null&&(item.mediaId.equals("amp-radio")||item.mediaId.startsWith("amp-podcast:"));
            float seconds=Math.max(1,getSharedPreferences("dj",MODE_PRIVATE).getInt("fade-seconds",3));
            float envelope=radio||duration<=0?1f:Math.min(Math.min(1f,at/(seconds*1000)),Math.max(0f,(duration-at)/(seconds*1000)));
            AudioDsp.playerEnvelope=envelope;
        }handler.postDelayed(this,40);
    }};
    static DjEngine dj(){if(instance==null)return null;if(instance.dj==null)instance.dj=new DjEngine(instance);return instance.dj;}
    private android.content.SharedPreferences settings;
    private final android.content.SharedPreferences.OnSharedPreferenceChangeListener changed=(prefs,key)->{
        if(key!=null&&key.startsWith("eq-"))AudioDsp.load(prefs);
        if(session!=null&&"repeat".equals(key))session.getPlayer().setRepeatMode(prefs.getBoolean("repeat",false)?Player.REPEAT_MODE_ALL:Player.REPEAT_MODE_OFF);
        if(session!=null&&"shuffle".equals(key))session.getPlayer().setShuffleModeEnabled(prefs.getBoolean("shuffle",false));
    };
    private final Runnable playerPlaylistChanged=()->{
        if(session==null)return;
        PlaylistPlaybackSource.changed(this,session.getPlayer());
        LiveJoinPanel.startIfSharing(this);
    };
    private final SharedPreferences.OnSharedPreferenceChangeListener playerPlaylistDraftChanged=(preferences,key)->{if("lists".equals(key))playerPlaylistChanged.run();};
    @Override public void onCreate() {
        super.onCreate();
        setMediaNotificationProvider(new androidx.media3.session.DefaultMediaNotificationProvider.Builder(this)
            .setNotificationId(playbackNotificationId).build());
        instance=this;PlaylistSync.listen(playerPlaylistChanged);getSharedPreferences("phone-playlists",0).registerOnSharedPreferenceChangeListener(playerPlaylistDraftChanged);
        // Every audible master uses the same gain, limiter and presentation clock.
        ownedOutput=new OwnedAudioOutput();
        loudnessProbes=new LoudnessProbeQueue(this);
        settings=getSharedPreferences("settings",MODE_PRIVATE);AudioDsp.load(settings);settings.registerOnSharedPreferenceChangeListener(changed);
        ExoPlayer player = new ExoPlayer.Builder(this,renderers(this,true))
            .setMediaSourceFactory(playbackSources())
            .setBandwidthMeter(new androidx.media3.exoplayer.upstream.DefaultBandwidthMeter.Builder(this).setInitialBitrateEstimate(220000).build())
            .setTrackSelector(new androidx.media3.exoplayer.trackselection.DefaultTrackSelector(this,new androidx.media3.exoplayer.trackselection.AdaptiveTrackSelection.Factory(2500,1500,2500,.7f)))
            .setLoadControl(new androidx.media3.exoplayer.DefaultLoadControl.Builder().setBufferDurationsMs(1500,6000,1000,1500).setPrioritizeTimeOverSizeThresholds(true).build()).build();
        player.setAudioAttributes(new AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(), true);
        player.setHandleAudioBecomingNoisy(true);
        player.setWakeMode(C.WAKE_MODE_LOCAL);
        try { player.setMediaItems(LibraryStore.read(this)); }
        catch (IllegalStateException error) { android.util.Log.e("AMPVerse", "Library load failed", error); }
        player.setRepeatMode(getSharedPreferences("settings", MODE_PRIVATE).getBoolean("repeat", false) ? Player.REPEAT_MODE_ALL : Player.REPEAT_MODE_OFF);
        player.setShuffleModeEnabled(settings.getBoolean("shuffle",false));
        player.addListener(new Player.Listener(){
            @Override public void onPlayWhenReadyChanged(boolean ready,int reason){if(instance!=PlaybackService.this||ready!=player.getPlayWhenReady())return;phoneControlChanged();if(ready)claimPlayer();else{if(!djOwner&&(reason==Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS||reason==Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY))suppressOwnedOutput(true);cancelRadioRetry();bufferingSince=0;hlsAttemptSince=0;}}
            @Override public void onPlaybackSuppressionReasonChanged(int reason){if(instance!=PlaybackService.this||djOwner)return;if(reason!=Player.PLAYBACK_SUPPRESSION_REASON_NONE)suppressOwnedOutput(true);else if(player.getPlayWhenReady())suppressOwnedOutput(false);}
            @Override public void onMediaItemTransition(androidx.media3.common.MediaItem item,int reason){
                notePhoneSource();bufferingSince=0;lastLiveCatchup=0;
                String selected=item!=null&&item.localConfiguration!=null?item.localConfiguration.uri.toString():"";
                if(!selected.equals(hlsAttemptUri)){hlsAttemptUri=selected;hlsReady=false;hlsAttemptSince=android.os.SystemClock.elapsedRealtime();}
                player.setWakeMode(isRadio(item)?C.WAKE_MODE_NETWORK:C.WAKE_MODE_LOCAL);
                if(!isRadio(item)){cancelRadioRetry();radioAttempts=0;}
            }
            @Override public void onMediaMetadataChanged(androidx.media3.common.MediaMetadata metadata){phoneStateChanged();}
            @Override public void onVolumeChanged(float volume){phoneStateChanged();}
            @Override public void onPositionDiscontinuity(Player.PositionInfo oldPosition,Player.PositionInfo newPosition,int reason){phoneControlChanged();}
            @Override public void onPlayerError(androidx.media3.common.PlaybackException error){retryRadio(player);}
            @Override public void onPlaybackStateChanged(int state){phoneStateChanged();bufferingSince=state==Player.STATE_BUFFERING?android.os.SystemClock.elapsedRealtime():0;if(state==Player.STATE_ENDED)retryRadio(player);}
            @Override public void onIsPlayingChanged(boolean playing){phoneStateChanged();if(playing){hlsReady=true;hlsAttemptSince=0;radioAttempts=0;cancelRadioRetry();}else{AudioDsp.spectrum=new float[24];AudioDsp.spectrumTime=0;}}
        });
        player.addAnalyticsListener(new androidx.media3.exoplayer.analytics.AnalyticsListener(){
            @Override public void onDownstreamFormatChanged(EventTime eventTime,androidx.media3.exoplayer.source.MediaLoadData data){
                if(data.trackFormat!=null){int bitrate=data.trackFormat.averageBitrate>0?data.trackFormat.averageBitrate:data.trackFormat.peakBitrate;
                    if(bitrate>0)StationMediaSourceFactory.report(player.getCurrentMediaItem(),"Adaptive AAC · "+(bitrate/1000)+" kbps");}
            }
        });
        session = new MediaSession.Builder(this, player).setSessionActivity(PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)).build();
        if(getSharedPreferences("settings",MODE_PRIVATE).getBoolean("owned-pcm-master-candidate",false))phoneBroadcast=new PhoneMasterBroadcast(ownedOutput.mixer,()->{
            try{return (PhoneMasterBroadcast.Encoder)Class.forName("cloud.gitwide.ampverse.FullPhoneMp3Encoder").getDeclaredConstructor(android.content.Context.class).newInstance(this);}
            catch(ReflectiveOperationException|LinkageError unavailable){throw new java.io.IOException("Full phone encoder unavailable",unavailable);}
        },text->{},onAir->{if(android.os.Looper.myLooper()==android.os.Looper.getMainLooper())phoneBroadcastAvailability(onAir);else handler.post(()->phoneBroadcastAvailability(onAir));});
        notePhoneSource();LiveJoinPanel.startIfSharing(this);handler.post(fades);handler.post(liveWatchdog);
    }
    private static boolean isRadio(androidx.media3.common.MediaItem item){return item!=null&&item.mediaId.equals("amp-radio");}
    private void cancelRadioRetry(){if(radioRetry!=null){handler.removeCallbacks(radioRetry);radioRetry=null;}}
    private void retryRadio(ExoPlayer player){retryRadio(player,false);}
    private void retryRadio(ExoPlayer player,boolean stalled){
        androidx.media3.common.MediaItem item=player.getCurrentMediaItem();
        if(!mayRecover(player)||radioRetry!=null)return;
        long delay=Math.min(6000,500L<<Math.min(4,radioAttempts++));
        radioRetry=()->{
            radioRetry=null;
            if(mayRecover(player)&&item.equals(player.getCurrentMediaItem())&&(player.getPlayerError()!=null||player.getPlaybackState()==Player.STATE_ENDED||(stalled&&player.getPlaybackState()==Player.STATE_BUFFERING))){
                if(hlsReady){hlsReady=false;hlsAttemptSince=android.os.SystemClock.elapsedRealtime();}
                StationMediaSourceFactory.report(item,"Adaptive AAC · reconnecting to live audio");
                player.setMediaItem(item);player.prepare();
            }
        };
        handler.postDelayed(radioRetry,delay);
    }
    private boolean mayRecover(ExoPlayer player){return LiveRecoveryPolicy.allowed(isRadio(player.getCurrentMediaItem()),player.getPlayWhenReady(),player.getPlaybackSuppressionReason()!=Player.PLAYBACK_SUPPRESSION_REASON_NONE,djOwner);}
    private final Runnable liveWatchdog=new Runnable(){public void run(){
        if(session!=null){
            ExoPlayer player=(ExoPlayer)session.getPlayer();
            androidx.media3.common.MediaItem item=player.getCurrentMediaItem();
            long now=android.os.SystemClock.elapsedRealtime();
            boolean hls=item!=null&&item.localConfiguration!=null&&StationMediaSourceFactory.adaptive(item.localConfiguration.uri);
            if(hls&&!hlsReady&&mayRecover(player)&&hlsAttemptSince==0)hlsAttemptSince=now;
            if(hls&&!hlsReady&&mayRecover(player)&&LiveRecoveryPolicy.preparationExpired(hlsAttemptSince,now)){
                android.net.Uri selected=item.localConfiguration.uri;
                android.net.Uri legacy=selected.buildUpon().path("/amp-protected.mp3").clearQuery()
                    .appendQueryParameter("server",selected.getQueryParameter("server")).appendQueryParameter("station",selected.getQueryParameter("station")).build();
                StationMediaSourceFactory.report(item,"Adaptive AAC unavailable · using protected MP3");
                cancelRadioRetry();
                player.setMediaItem(item.buildUpon().setUri(legacy).setMimeType(androidx.media3.common.MimeTypes.AUDIO_MPEG)
                    .setLiveConfiguration(new androidx.media3.common.MediaItem.LiveConfiguration.Builder().build()).build());player.prepare();
            }else if(LiveRecoveryPolicy.retryError(mayRecover(player),player.getPlayerError()!=null,player.getPlaybackState()==Player.STATE_ENDED)){
                // A retry timer may have elapsed while focus was suppressed.
                // Reconsider the still-requested stream after focus returns.
                retryRadio(player);
            }else if(mayRecover(player)&&item!=null&&item.localConfiguration!=null&&(StationMediaSourceFactory.adaptive(item.localConfiguration.uri)||ProtectedCastSource.accepts(item.localConfiguration.uri))){
                if(player.getPlaybackState()==Player.STATE_BUFFERING){
                    if(bufferingSince==0)bufferingSince=now;
                    if(LiveRecoveryPolicy.stalled(bufferingSince,now))retryRadio(player,true);
                }else{
                    bufferingSince=0;
                    long offset=player.getCurrentLiveOffset();
                    if(player.isPlaying()&&offset!=C.TIME_UNSET&&LiveRecoveryPolicy.behind(offset,now,lastLiveCatchup)){
                        lastLiveCatchup=now;StationMediaSourceFactory.report(item,"Adaptive AAC · catching up to live audio");player.seekToDefaultPosition();
                    }
                }
            }else{bufferingSince=0;if(!mayRecover(player))hlsAttemptSince=0;}
        }
        handler.postDelayed(this,500);
    }};
    static androidx.media3.exoplayer.DefaultRenderersFactory renderers(android.content.Context context) {return renderers(context,false);}
    static androidx.media3.exoplayer.DefaultRenderersFactory renderers(android.content.Context context,boolean playerFade) {
        return renderers(context,playerFade,playerFade?OwnedPcmMixer.Source.PLAYER:OwnedPcmMixer.Source.PRIVATE_CUE);
    }
    static androidx.media3.exoplayer.DefaultRenderersFactory renderers(android.content.Context context,boolean playerFade,OwnedPcmMixer.Source source) {
        androidx.media3.exoplayer.DefaultRenderersFactory renderers=new androidx.media3.exoplayer.DefaultRenderersFactory(context){
            @Override protected void buildAudioRenderers(android.content.Context context,int extensionMode,androidx.media3.exoplayer.mediacodec.MediaCodecSelector selector,boolean decoderFallback,androidx.media3.exoplayer.audio.AudioSink sink,android.os.Handler handler,androidx.media3.exoplayer.audio.AudioRendererEventListener listener,java.util.ArrayList<androidx.media3.exoplayer.Renderer> renderers){
                if(sink instanceof OwnedMediaAudioSink)renderers.add(new StreamAudioRenderer(context,getCodecAdapterFactory(),selector,decoderFallback,handler,listener,(OwnedMediaAudioSink)sink));
                else super.buildAudioRenderers(context,extensionMode,selector,decoderFallback,sink,handler,listener,renderers);
            }
            @Override protected androidx.media3.exoplayer.audio.AudioSink buildAudioSink(android.content.Context context,boolean floating,boolean playbackParameters){
                OwnedAudioOutput owned=ownedOutput();
                if(source!=OwnedPcmMixer.Source.PRIVATE_CUE){
                    if(owned==null)throw new IllegalStateException("Phone playback service is not ready. Reopen Player and retry.");
                    // The sink initializes hardware on its PCM callback, where Media3 can report
                    // and retry a failure without switching output or dropping normalization.
                    return new OwnedMediaAudioSink(owned,source,playerFade);
                }
                return new androidx.media3.exoplayer.audio.DefaultAudioSink.Builder(context).setEnableFloatOutput(false).setAudioProcessors(new androidx.media3.common.audio.AudioProcessor[]{new AudioDsp(playerFade,source)}).build();
            }
        };
        return renderers;
    }
    @Override public int onStartCommand(Intent intent,int flags,int startId) {
        if(intent!=null&&ExternalAudio.GRANT_ACTION.equals(intent.getAction()))return START_NOT_STICKY;
        return super.onStartCommand(intent,flags,startId);
    }
    @Override public MediaSession onGetSession(MediaSession.ControllerInfo info) {
        if(!info.isTrusted()&&getPackageManager().checkSignatures(info.getUid(),android.os.Process.myUid())!=android.content.pm.PackageManager.SIGNATURE_MATCH)return null;
        return session;
    }
    @Override public void onDestroy() {
        LiveJoinPanel.playbackClosed();
        PlaylistSync.unlisten(playerPlaylistChanged);getSharedPreferences("phone-playlists",0).unregisterOnSharedPreferenceChangeListener(playerPlaylistDraftChanged);
        notificationGate.close();
        handler.removeCallbacks(fades);handler.removeCallbacks(liveWatchdog);cancelRadioRetry();
        if(phoneBroadcast!=null){phoneBroadcast.close();phoneBroadcast=null;}if(phoneAudioStream!=null){phoneAudioStream.close();phoneAudioStream=null;}receiverReady=null;
        phoneRemoteVersion++;if(phoneRemote!=null){phoneRemote.close();phoneRemote=null;}
        instance=null;
        if(dj!=null){dj.close(this);dj=null;}
        if(loudnessProbes!=null){loudnessProbes.close();loudnessProbes=null;}
        if(settings!=null)settings.unregisterOnSharedPreferenceChangeListener(changed);
        if (session != null) { session.getPlayer().release(); session.release(); }
        if(ownedOutput!=null){ownedOutput.close();ownedOutput=null;}
        super.onDestroy();
    }
    private String remoteSourceId()throws java.io.IOException{
        android.content.SharedPreferences saved=getSharedPreferences("device-identity",0);
        String id=saved.getString("source-id","");
        if(id.isEmpty()){id=java.util.UUID.randomUUID().toString();if(!saved.edit().putString("source-id",id).commit())throw new java.io.IOException("Could not save player identity");}
        return id;
    }
}
