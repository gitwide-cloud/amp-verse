package cloud.gitwide.ampverse;

import android.content.*;
import android.media.*;
import android.os.*;
import androidx.media3.common.*;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.session.MediaSession;
import java.util.*;
import java.io.File;
import org.json.*;

/** Service-owned decks. Views never own or release live playback. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class DjEngine {
    static final int AMBER=0xffffbf24, CYAN=0xff22d4ed;
    final ExoPlayer[] decks=new ExoPlayer[4]; // A, B, left cue, right cue
    private final HeldSectionLoop[] sectionLoops=new HeldSectionLoop[4];
    private final androidx.media3.exoplayer.PlayerMessage[] loopEdges=new androidx.media3.exoplayer.PlayerMessage[4];
    private String loopSource(int deck){MediaItem item=decks[deck].getCurrentMediaItem();return item==null?"":item.mediaId+"\n"+(item.localConfiguration==null?"":item.localConfiguration.uri);}
    boolean sectionLoopActive(int deck){return sectionLoops[deck]!=null&&sectionLoops[deck].active();}
    void cancelLoopMark(int deck){if(sectionLoops[deck]!=null&&!sectionLoops[deck].active())cancelSectionLoop(deck);}
    void clickLoop(int deck){if(sectionLoops[deck]!=null&&!sectionLoops[deck].active())releaseLoop(deck);else holdLoop(deck);}
    void cancelSectionLoop(int deck){if(loopEdges[deck]!=null)loopEdges[deck].cancel();loopEdges[deck]=null;sectionLoops[deck]=null;}
    void holdLoop(int deck){
        if(sectionLoopActive(deck)){cancelSectionLoop(deck);message="Loop released · playback continues.";return;}
        if(decks[deck].getCurrentMediaItem()==null||!decks[deck].isCurrentMediaItemSeekable()){message="Load a seekable song before marking a loop.";return;}
        if(mixing||(scratch!=null&&scratch.any())){message="Finish the mix or scratch before marking a loop.";return;}
        cancelSectionLoop(deck);sectionLoops[deck]=new HeldSectionLoop(loopSource(deck),decks[deck].getCurrentPosition());message="Hold Loop through the section; release to repeat it.";
    }
    void releaseLoop(int deck){
        HeldSectionLoop loop=sectionLoops[deck];if(loop==null||loop.active())return;
        if(!loop.source.equals(loopSource(deck))||!loop.finish(decks[deck].getCurrentPosition(),decks[deck].getDuration())){cancelSectionLoop(deck);message="Hold Loop while the section plays, then release.";return;}
        decks[deck].setRepeatMode(Player.REPEAT_MODE_OFF);
        loopEdges[deck]=decks[deck].createMessage((type,payload)->{if(sectionLoops[deck]!=loop)return;if(!loop.source.equals(loopSource(deck))){cancelSectionLoop(deck);return;}if(scratch!=null)scratch.invalidate(deck);decks[deck].seekTo(loop.start);}).setLooper(Looper.getMainLooper()).setPosition(loop.end).setDeleteAfterDelivery(false).send();
        if(scratch!=null)scratch.invalidate(deck);decks[deck].seekTo(loop.start);message="Section looping · tap Loop to release.";
    }
    final MediaItem[] staged=new MediaItem[4];
    final long[] stagedPosition=new long[4];
    final long[] loadedEntry=new long[4];
    private long styleRevision;
    private final long[] loadedStyleRevision=new long[4];
    final boolean[] cueMode=new boolean[2],collapsed=new boolean[2];
    final float[] samplerVolume={.7f,.7f};
    final String[][] samples=new String[2][9], names=new String[2][9];
    final boolean[][] loops=new boolean[2][9];
    final int[][] sampleIds=new int[2][9], streams=new int[2][9];
    private final Set<Integer> ready=new HashSet<>();
    private final SoundPool pool;
    private final OwnedSamplerAudio ownedSamples;
    private final SharedPreferences prefs;
    private final Context context;
    private final List<MediaSession> sessions=new ArrayList<>();
    private final Handler handler=new Handler(Looper.getMainLooper());
    private final AudioManager manager;
    private final AudioFocusRequest focus;
    private final Runnable mixTick=this::advanceMix;
    private long mixStarted,mixWaitingSince;
    private float mixFrom,mixTo;
    private long mixDuration=8000;
    int fadeSeconds=3;
    private int mixOutgoing;
    private boolean mixing,closed;
    private java.util.concurrent.Future<?> contentWork;
    private boolean contentSaving,contentNeedsCheck;
    private final ContentReviewProtocol.SavedReview[] pendingContent=new ContentReviewProtocol.SavedReview[4];
    static final class ContentMark {
        private final DjEngine owner;private final int deck;private final MediaItem item;
        private final ContentReviewProtocol.Review request;
        private ContentMark(DjEngine owner,int deck,MediaItem item)throws Exception{this.owner=owner;this.deck=deck;this.item=item;request=ContentReviewProtocol.capture(owner.context,item);}
        String title(){return item.mediaMetadata.title==null?"this song":item.mediaMetadata.title.toString();}
    }
    boolean contentSaving(){return contentSaving;}
    boolean contentPending(int deck){return pendingContent[deck]!=null;}
    ContentMark captureContent(int deck)throws Exception{
        if(closed||contentSaving)throw new IllegalStateException("A content marking is already being saved.");
        adoptPendingContent(deck);
        if(pendingContent[deck]!=null)throw new IllegalStateException("The saved marking is waiting for this song to finish preparing.");
        MediaItem item=decks[deck].getCurrentMediaItem();if(item==null)throw new IllegalStateException("Load a song first.");
        return new ContentMark(this,deck,item);
    }
    void markContent(ContentMark mark,String next){
        if(closed||contentSaving||mark.owner!=this||!mark.item.equals(decks[mark.deck].getCurrentMediaItem())){message="The selected song changed. Open Mark content again.";return;}
        contentSaving=true;message="Saving content marking "+mark.request.destination()+"…";
        try{contentWork=ContentReviewProtocol.submit(()->{
            try{ContentReviewProtocol.SavedReview saved=mark.request.save(next);handler.post(()->{if(closed)return;contentSaving=false;applyContent(saved);});}
            catch(Exception error){handler.post(()->{if(closed)return;contentSaving=false;message="Content marking not confirmed: "+error.getMessage();PlaybackService.phoneStateChanged();});}
        });}catch(java.util.concurrent.RejectedExecutionException busy){contentSaving=false;message="Another content marking is still waiting for its server. Try again when it finishes.";}
    }
    private void updateContent(List<MediaItem> items,ContentReviewProtocol.SavedReview saved)throws Exception{
        for(int i=0;i<items.size();i++){MediaItem changed=saved.adopt(items.get(i));if(changed!=null)items.set(i,changed);}
    }
    void applyContent(ContentReviewProtocol.SavedReview saved){
        try{
            for(int deck=0;deck<decks.length;deck++){
                if(saved.adopt(decks[deck].getCurrentMediaItem())!=null){pendingContent[deck]=saved;adoptPendingContent(deck);}
                MediaItem changed=saved.adopt(staged[deck]);if(changed!=null)staged[deck]=changed;
            }
            updateContent(autoQueue,saved);updateContent(autoSource,saved);saved.refreshSession();
            plannedAuto=-1;contentNeedsCheck=true;message="Marked "+saved.label+" "+saved.destination()+".";PlaybackService.phoneStateChanged();
        }catch(Exception error){contentRefreshFailed("Content marking saved; phone metadata could not refresh: "+error.getMessage());}
    }
    private void adoptPendingContent(int deck)throws Exception{
        ContentReviewProtocol.SavedReview saved=pendingContent[deck];if(saved==null)return;
        MediaItem changed=saved.adopt(decks[deck].getCurrentMediaItem());
        if(changed==null){pendingContent[deck]=null;return;}
        if(decks[deck].getPlaybackState()!=Player.STATE_READY)return;
        pendingContent[deck]=null;
        try{decks[deck].replaceMediaItem(decks[deck].getCurrentMediaItemIndex(),changed);}
        catch(RuntimeException error){pendingContent[deck]=saved;throw error;}
    }
    private void contentSourceReady(int deck){
        try{adoptPendingContent(deck);}
        catch(Exception error){contentRefreshFailed("Content marking saved; reopen this song to refresh its marking: "+error.getMessage());}
    }
    private void contentRefreshFailed(String issue){
        if(mixing&&reportAutomatic){int outgoing=mixOutgoing;cancelMix();pause(1-outgoing);setFader(outgoing);}
        auto=false;handler.removeCallbacks(autoTick);message=issue;PlaybackService.phoneStateChanged();
    }
    final PhoneMixReportCapture mixReports;
    private boolean mixReportStarted;
    private String reportStyle;
    private boolean reportAutomatic;
    private long notificationPauseAt;
    private final boolean[] notificationResume=new boolean[2];
    private int notificationFocus;
    private boolean notificationBatch;
    boolean notificationTransportBatch(){return notificationBatch;}
    int notificationDeck(){
        if(notificationBatch)return notificationFocus;
        int preferred=fader<.5f?0:1,other=1-preferred;
        if(active(preferred))notificationFocus=preferred;
        else if(active(other))notificationFocus=other;
        else if(decks[notificationFocus].getCurrentMediaItem()==null){
            if(decks[preferred].getCurrentMediaItem()!=null)notificationFocus=preferred;
            else if(decks[other].getCurrentMediaItem()!=null)notificationFocus=other;
        }
        return notificationFocus;
    }
    private void pauseFromNotification(){
        if(notificationPauseAt!=0)return;
        notificationDeck();notificationPauseAt=SystemClock.uptimeMillis();
        for(int side=0;side<2;side++)notificationResume[side]=decks[side].getPlayWhenReady();
        handler.removeCallbacks(autoTick);handler.removeCallbacks(mixTick);
        notificationBatch=true;
        try{
            if(scratch!=null)scratch.pauseAll();
            for(int side=0;side<2;side++)decks[side].pause();
            stopSamplerPads();
        }finally{notificationBatch=false;}
        PlaybackService.djNotificationChanged();
    }
    private void playFromNotification(int selected){
        if(notificationPauseAt==0){play(selected);return;}
        long elapsed=SystemClock.uptimeMillis()-notificationPauseAt;notificationPauseAt=0;
        if(mixStarted!=0)mixStarted+=elapsed;
        if(mixWaitingSince!=0)mixWaitingSince+=elapsed;
        notificationBatch=true;
        try{for(int side=0;side<2;side++){boolean resume=notificationResume[side];notificationResume[side]=false;if(resume)play(side);}}
        finally{notificationBatch=false;}
        PlaybackService.djNotificationChanged();
        if(mixing)handler.post(mixTick);
        if(auto)handler.post(autoTick);
    }
    private void stopFromNotification(){
        notificationDeck();notificationBatch=true;
        try{notificationPauseAt=0;java.util.Arrays.fill(notificationResume,false);pauseAll();stop(0);stop(1);}
        finally{notificationBatch=false;}
        PlaybackService.djNotificationChanged();
    }

    private float remoteMaster=Float.NaN,remoteFader=Float.NaN;
    private VinylScratch scratch;
    final List<MediaItem> autoQueue=new ArrayList<>();
    boolean auto;
    private final Set<String> requests=new LinkedHashSet<>();
    private int nextAuto;
    private JSONObject autoRules=new JSONObject();
    private PlaylistMembership playlistMembership;private boolean membershipBound;
    private final Runnable playlistChanged=this::refreshPlaylistMembership;
    private final SharedPreferences.OnSharedPreferenceChangeListener playlistDraftChanged=(preferences,key)->{if("lists".equals(key))refreshPlaylistMembership();};
    private void refreshPlaylistMembership(){
        if(closed||!autoRules.has("id")){playlistMembership=null;return;}
        try{
            JSONObject current=null,mappings=new JSONObject();boolean server=autoRules.has("_sync_envelope");
            if(server){current=PlaylistSync.current(context,autoRules);mappings=PlaylistSync.stateFor(context,current).getJSONObject("mappings");}
            else{JSONArray lists=PhonePlaylists.local(context);for(int index=0;index<lists.length();index++){JSONObject row=lists.getJSONObject(index);if(autoRules.getString("id").equals(row.optString("id"))){current=row;break;}}}
            if(current==null){playlistMembership=membershipBound?PlaylistMembership.unavailable():null;return;}
            membershipBound=true;
            JSONObject envelope=current.optJSONObject("_sync_envelope"),document=envelope==null?current:envelope.getJSONObject("document");
            playlistMembership=PlaylistMembership.capture(document,envelope==null?current.optBoolean("smart"):"smart".equals(envelope.getString("kind")),server,mappings);plannedAuto=-1;
        }catch(PlaylistSync.PlaylistMissingException missing){playlistMembership=PlaylistMembership.unavailable();}
        catch(Exception error){message="Playlist changes could not be read. The existing queue is kept; refresh the playlist to apply changes.";}
    }
    private boolean liveStyleOverride;
    private int plannedAuto=-1;
    private DjLogic.Selection reportSelection;
    private String reportSelectionOutgoing="";
    private long reportSelectionRevision;
    String mixStyle(){String value=autoRules.optString("style","Steady");return value.equalsIgnoreCase("Hype")?"Hype":value.equalsIgnoreCase("Chill")?"Chill":"Steady";}
    /** Session-only controls: never edit the playlist or interrupt either live deck. */
    void mixStyle(String style){
        if(!Arrays.asList("Hype","Steady","Chill").contains(style))throw new IllegalArgumentException("Unknown mixing style");
        if(!mixStyle().equals(style))styleRevision++;
        try{autoRules.put("style",style);}catch(JSONException error){throw new IllegalStateException(error);}
        liveStyleOverride=true;plannedAuto=-1;
        message=style+" · applies to upcoming mixes.";PlaybackService.phoneStateChanged();
    }
    private void planAuto(int current,int other){
        if(!(liveStyleOverride||autoRules.optBoolean("smart"))||plannedAuto==nextAuto||nextAuto>=autoQueue.size()||active(other)||mixing)return;
        plannedAuto=nextAuto;
        // Explicit requests keep their place. Score remaining songs once, not
        // each UI/audio tick, using the existing tempo/key/energy policy.
        if(requests.contains(autoQueue.get(nextAuto).mediaId))return;
        // The queue already contains the user's explicit progression. A style
        // change may alter entry/exit policy, but must not rewrite that ramp.
        if(autoRules.optJSONObject("energy_progression")!=null)return;
        List<MediaItem> pending=new ArrayList<>(autoQueue.subList(nextAuto,autoQueue.size()));
        pending.removeIf(item->requests.contains(item.mediaId)||!contentAllowed(item));
        JSONObject rankingRules;
        try{
            rankingRules=new JSONObject(autoRules.toString());
            double target=rankingRules.optDouble("energy",Double.NaN);
            if((!Double.isFinite(target)||target<0||target>1)&&rankingRules.optJSONObject("energy_progression")==null)
                rankingRules.put("energy",SharedDjLogic.styleTarget(mixStyle(),(nextAuto+1)/(double)Math.max(1,autoQueue.size())));
        }catch(JSONException error){message="Upcoming mix settings could not be read.";return;}
        long keyExit=PhoneMixSections.exit(preparation(decks[current].getCurrentMediaItem()),autoRules,loadedEntry[current],cueOut(decks[current].getCurrentMediaItem(),decks[current].getDuration()),fadeSeconds*decks[current].getPlaybackParameters().speed);
        reportSelection=DjLogic.rank(context,decks[current].getCurrentMediaItem(),pending,rankingRules,Collections.emptyList(),loadedAutoItems(other),keyExit>0?keyExit/1000.:Double.NaN,decks[current].getPlaybackParameters().speed);
        if(!reportSelection.error.isEmpty()){auto=false;handler.removeCallbacks(autoTick);message=reportSelection.error;PlaybackService.phoneStateChanged();return;}
        reportSelectionOutgoing=decks[current].getCurrentMediaItem()==null?"":decks[current].getCurrentMediaItem().mediaId;reportSelectionRevision=styleRevision;
        MediaItem next=reportSelection.item;
        if(next!=null){int index=nextAuto+autoQueue.subList(nextAuto,autoQueue.size()).indexOf(next);autoQueue.remove(index);autoQueue.add(nextAuto,next);}
    }
    private boolean contentAllowed(MediaItem item){
        if(item==null||playlistMembership!=null&&!playlistMembership.allows(item.mediaId,PhonePlaylistDislike.serverKey(item)))return false;
        if(!PhoneSmartRules.requiresContent(autoRules))return true;
        try{for(ContentReviewProtocol.SavedReview pending:pendingContent)if(pending!=null){MediaItem changed=pending.adopt(item);if(changed!=null){item=changed;break;}}return PhoneSmartRules.allowsContent(preparation(item),autoRules);}
        catch(Exception invalid){return false;}
    }
    private boolean prepareAutoDeck(int deck){
        int selected=-1;
        for(int attempt=0;attempt<2;attempt++){
            for(int candidate=nextAuto;candidate<autoQueue.size();candidate++){
                MediaItem item=autoQueue.get(candidate),loaded=decks[deck].getCurrentMediaItem();
                if(!contentAllowed(item)||loaded!=null&&loaded.mediaId.equals(item.mediaId)&&!contentAllowed(loaded))continue;
                boolean conflict=false;
                for(int other=0;other<decks.length;other++)if(other!=deck)conflict|=PhoneSongIdentity.same(item,decks[other].getCurrentMediaItem());
                if(!conflict){selected=candidate;break;}
            }
            if(selected>=0||attempt>0||!refillAuto())break;
        }
        if(selected<0){auto=false;message="No distinct next song is available; current deck retained.";return false;}
        if(selected!=nextAuto){MediaItem distinct=autoQueue.remove(selected);autoQueue.add(nextAuto,distinct);plannedAuto=-1;}
        MediaItem next=autoQueue.get(nextAuto),loaded=decks[deck].getCurrentMediaItem();
        if(!active(deck)&&(loaded==null||!next.mediaId.equals(loaded.mediaId)||loadedStyleRevision[deck]!=styleRevision))
            load(deck,next,DjLogic.entry(next,autoRules));
        return true;
    }
    private boolean autoStreamed;
    String playlistName(){if(autoSource.isEmpty())return "";String name=autoRules.optString("name","").trim();JSONObject envelope=autoRules.optJSONObject("_sync_envelope");if(name.isEmpty()&&envelope!=null){JSONObject document=envelope.optJSONObject("document");if(document!=null)name=document.optString("name","").trim();}return name.isEmpty()?"Playlist":name;}
    boolean playlistStreamed(){return !autoSource.isEmpty()&&autoStreamed;}
    private final List<MediaItem> autoSource=new ArrayList<>();
    private final Deque<String> recentAuto=new ArrayDeque<>();
    private final Deque<MediaItem> recentAutoItems=new ArrayDeque<>();
    private List<MediaItem> loadedAutoItems(int destination){List<MediaItem> result=new ArrayList<>();for(int n=0;n<decks.length;n++)if(n!=destination&&decks[n].getCurrentMediaItem()!=null)result.add(decks[n].getCurrentMediaItem());return result;}
    private void rememberAuto(MediaItem item){if(item==null)return;recentAuto.addLast(item.mediaId);recentAutoItems.addLast(item);int limit=Math.max(1,autoRules.optInt("recent_repeat",5));while(recentAuto.size()>limit)recentAuto.removeFirst();while(recentAutoItems.size()>limit)recentAutoItems.removeFirst();}
    private boolean refillAuto(){
        if(!autoRules.optBoolean("smart")||autoRules.optString("fallback","relax_recent").equals("stop")||autoSource.isEmpty())return false;
        List<MediaItem> eligible=autoSource;
        if(PhoneSmartRules.requiresContent(autoRules)||playlistMembership!=null){
            eligible=new ArrayList<>();for(MediaItem item:autoSource)if(contentAllowed(item))eligible.add(item);
        }
        int active=fader<.5?0:1;MediaItem current=decks[active].getCurrentMediaItem();
        List<MediaItem> next=PhoneSmartRules.repeatCandidates(eligible,recentAutoItems,current,loadedAutoItems(1-active),autoRules.optInt("recent_repeat",5));
        if(next.isEmpty())return false;
        autoQueue.clear();autoQueue.addAll(next);nextAuto=0;plannedAuto=-1;return true;
    }

    private final Runnable autoTick=this::advanceAuto;
    float fader=0,master=.75f;
    int destination=0;
    String message="Load a song into A or B. Cue decks are independent.";
    DjEngine(PlaybackService service) {
        context=service;mixReports=new PhoneMixReportCapture(service);prefs=service.getSharedPreferences("dj",Context.MODE_PRIVATE);fadeSeconds=Math.max(1,Math.min(30,prefs.getInt("fade-seconds",3)));
        manager=(AudioManager)service.getSystemService(Context.AUDIO_SERVICE);
        focus=new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).build()).setOnAudioFocusChangeListener(change->{if(change<0&&PlaybackService.djOwnsOutput(this)){PlaybackService.suppressOwnedOutput(true);pauseAll();}},handler).build();
        for(int i=0;i<4;i++) {
            decks[i]=new ExoPlayer.Builder(service,PlaybackService.renderers(service,false,i==0?OwnedPcmMixer.Source.DECK_A:i==1?OwnedPcmMixer.Source.DECK_B:OwnedPcmMixer.Source.PRIVATE_CUE)).setMediaSourceFactory(i<2?service.playbackSources():new StationMediaSourceFactory(service)).build();
            decks[i].setAudioAttributes(new androidx.media3.common.AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),false);
            decks[i].setHandleAudioBecomingNoisy(true);decks[i].setWakeMode(C.WAKE_MODE_LOCAL);
            final int deck=i;
            decks[i].addListener(new Player.Listener(){@Override public void onIsPlayingChanged(boolean playing){if(deck<2&&PlaybackService.djNotificationCurrent(deck))PlaybackService.djNotificationChanged();}@Override public void onPlaybackStateChanged(int state){if(state==Player.STATE_READY)contentSourceReady(deck);if(deck<2)PlaybackService.phoneStateChanged();}@Override public void onMediaMetadataChanged(androidx.media3.common.MediaMetadata metadata){if(deck<2)PlaybackService.phoneStateChanged();}@Override public void onPlayWhenReadyChanged(boolean ready,int reason){if(deck<2)PlaybackService.phoneControlChanged();if(ready&&decks[deck].getPlayWhenReady()){if(scratch!=null&&scratch.busy(deck))scratch.invalidate(deck);if(deck<2)PlaybackService.claimDj();}}@Override public void onPlayerError(PlaybackException error){if(scratch!=null)scratch.invalidate(deck);message=title(deck)+": "+error.getErrorCodeName();}@Override public void onMediaItemTransition(MediaItem item,int reason){contentSourceReady(deck);if(sectionLoops[deck]!=null&&!sectionLoops[deck].source.equals(loopSource(deck)))cancelSectionLoop(deck);if(deck<2)PlaybackService.phoneSourceChanged();if(scratch!=null)scratch.invalidate(deck);}@Override public void onPositionDiscontinuity(Player.PositionInfo oldPosition,Player.PositionInfo newPosition,int reason){if(deck<2)PlaybackService.phoneControlChanged();if(scratch!=null&&scratch.busy(deck))scratch.invalidate(deck);}});
            // Private cue decks are local audition paths, never platform media sessions.
            if(i<2){
            // Remote/notification commands silence scratch before the normal player can run.
            Player guarded=new ForwardingPlayer(decks[i]){
                private void stopScratch(){if(scratch!=null)scratch.invalidate(deck);}
                @Override public void play(){stopScratch();if(deck<2)playFromNotification(deck);else super.play();}
                @Override public void pause(){stopScratch();if(deck<2)pauseFromNotification();else super.pause();}
                @Override public void setPlayWhenReady(boolean ready){stopScratch();if(deck<2){if(ready)playFromNotification(deck);else pauseFromNotification();}else super.setPlayWhenReady(ready);}
                @Override public void seekTo(long position){stopScratch();super.seekTo(position);}
                @Override public void seekTo(int index,long position){stopScratch();super.seekTo(index,position);}
                @Override public void stop(){
                    // Android can retire an old card after its token has been replaced.
                    // A command for that old source cannot stop the current room mix.
                    if(deck<2&&!PlaybackService.djNotificationCurrent(deck))return;
                    stopScratch();if(deck<2)stopFromNotification();else super.stop();
                }
            };
            MediaSession session=new MediaSession.Builder(service,guarded).setId("dj-"+i).build();sessions.add(session);service.addSession(session);
            }
        }
        scratch=new VinylScratch(service,decks,text->message=text,PlaybackService::claimDjForScratch);
        OwnedAudioOutput owned=PlaybackService.ownedOutput();
        ownedSamples=owned==null?null:new OwnedSamplerAudio(owned,(id,success)->{if(success)ready.add(id);else message="Effect could not decode within the ten-second memory budget. Try a short local WAV or MP3.";});
        pool=ownedSamples!=null?null:new SoundPool.Builder().setMaxStreams(18).setAudioAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).setContentType(android.media.AudioAttributes.CONTENT_TYPE_MUSIC).build()).build();
        if(pool!=null)pool.setOnLoadCompleteListener((sound,id,status)->{if(status==0)ready.add(id);else message="Effect could not be decoded. Try a short WAV or MP3.";});
        for(int side=0;side<2;side++) {
            cueMode[side]=prefs.getBoolean("cue-"+side,false);collapsed[side]=prefs.getBoolean("collapsed-"+side,false);samplerVolume[side]=prefs.getFloat("sample-volume-"+side,.7f);
            decks[side+2].setVolume(prefs.getFloat("cue-volume-"+side,.7f));
            for(int pad=0;pad<9;pad++) {
                samples[side][pad]=prefs.getString("sample-"+side+"-"+pad,"");names[side][pad]=prefs.getString("name-"+side+"-"+pad,"PAD "+(pad+1));loops[side][pad]=prefs.getBoolean("loop-"+side+"-"+pad,false);
                if(!samples[side][pad].isEmpty()&&new java.io.File(samples[side][pad]).isFile())sampleIds[side][pad]=loadSample(samples[side][pad]);
            }
        }
        destination=prefs.getInt("destination",0)==1?1:0;setFader(0);
        for(int i=0;i<4;i++){String uri=prefs.getString("prepared-uri-"+i,"");if(!uri.isEmpty())try{android.net.Uri parsed=android.net.Uri.parse(uri);java.io.File file=new java.io.File(parsed.getPath());if(("content".equals(parsed.getScheme())&&readable(service,parsed))||("file".equals(parsed.getScheme())&&file.isFile()&&file.getCanonicalPath().startsWith(service.getFilesDir().getCanonicalPath()+java.io.File.separator))){MediaItem item=new MediaItem.Builder().setMediaId(prefs.getString("prepared-id-"+i,file.getName())).setUri(parsed).setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setTitle(prefs.getString("prepared-title-"+i,file.getName())).setExtras(preparedExtras(prefs.getString("prepared-metadata-"+i,"{}"))).build()).build();decks[i].setMediaItem(item,prefs.getLong("prepared-position-"+i,0));decks[i].prepare();decks[i].pause();}}catch(Exception error){message="A previously prepared phone track is unavailable.";}}

        PlaylistSync.listen(playlistChanged);context.getSharedPreferences("phone-playlists",0).registerOnSharedPreferenceChangeListener(playlistDraftChanged);
    }
    private static boolean readable(Context context,android.net.Uri uri){try(android.content.res.AssetFileDescriptor descriptor=context.getContentResolver().openAssetFileDescriptor(uri,"r")){return descriptor!=null;}catch(Exception e){return false;}}
    private final MediaItem[] keyItems=new MediaItem[4];
    private final PhoneKeyTimeline.Cursor[] keyCursors=new PhoneKeyTimeline.Cursor[4];
    private final String[] keyErrors=new String[4];
    private final String[] keySources=new String[4];
    String currentKey(int deck){
        MediaItem item=decks[deck].getCurrentMediaItem();
        if(item==null){keyItems[deck]=null;keyCursors[deck]=null;keyErrors[deck]=null;keySources[deck]=null;return "";}
        String manual=context.getSharedPreferences("phone-track-details",0).getString(item.mediaId+":key","");
        if(!manual.isEmpty())return manual;
        String source=item.mediaMetadata.extras==null?"{}":item.mediaMetadata.extras.getString("amp-preparation","{}");
        if(keyItems[deck]!=item||!java.util.Objects.equals(keySources[deck],source)){keyItems[deck]=item;keySources[deck]=source;keyCursors[deck]=null;keyErrors[deck]=null;
            try{keyCursors[deck]=PhoneKeyTimeline.read(preparation(item));}catch(IllegalArgumentException error){keyErrors[deck]=error.getMessage();}}
        if(keyErrors[deck]!=null)return "Key unavailable";
        try{PhoneKeyTimeline.Key key=keyCursors[deck].at(scratchPosition(deck)/1000.);return key.code==0?"--":(key.code>12?key.code-12:key.code)+(key.code>12?"B":"A");}
        catch(IllegalArgumentException error){return "Key unavailable";}
    }
    static JSONObject preparation(MediaItem item){try{JSONObject prep=new JSONObject(item!=null&&item.mediaMetadata.extras!=null?item.mediaMetadata.extras.getString("amp-preparation","{}"):"{}");if(prep.optBoolean("sync_source_changed")&&!prep.optBoolean("manual_override")){for(String key:new String[]{"bpm","beat_offset","key","harmonic_key","analysis","energy_profile","energy","perceptual_energy","energy_profile_method","section_activity","auto_mix_sections","key_timeline","stems","cues"})prep.remove(key);prep.put("cue_in",0).remove("cue_out");}return prep;}catch(Exception e){return new JSONObject();}}
    static Bundle preparedExtras(String json){Bundle extras=new Bundle();extras.putString("amp-preparation",json);return extras;}
    void usedPrivateTokens(java.util.Set<String> active){
        for(ExoPlayer deck:decks)if(deck!=null)for(int n=0;n<deck.getMediaItemCount();n++)active.add(PrivateLibraryPlayback.token(deck.getMediaItemAt(n)));
        for(MediaItem item:staged)active.add(PrivateLibraryPlayback.token(item));for(MediaItem item:autoQueue)active.add(PrivateLibraryPlayback.token(item));for(MediaItem item:autoSource)active.add(PrivateLibraryPlayback.token(item));
    }
    boolean usesOfflineFolder(String prefix){
        java.util.function.Predicate<MediaItem> inside=item->item!=null&&item.localConfiguration!=null&&item.localConfiguration.uri.toString().startsWith(prefix);
        for(ExoPlayer deck:decks)if(deck!=null)for(int n=0;n<deck.getMediaItemCount();n++)if(inside.test(deck.getMediaItemAt(n)))return true;
        for(MediaItem item:staged)if(inside.test(item))return true;
        return autoQueue.stream().anyMatch(inside)||autoSource.stream().anyMatch(inside);
    }
    /** Retire rejected downloaded files without interrupting an audible deck. Main thread only. */
    Set<String> retireOfflineFiles(Set<String> uris){
        java.util.function.Predicate<MediaItem> rejected=item->item!=null&&item.localConfiguration!=null&&uris.contains(item.localConfiguration.uri.toString());
        return retireOfflineFiles(rejected,uris::contains);
    }

    // Explicit removal only. Ordinary pruning never interrupts an audible deck.
    void detachDownload(String prefix)throws java.io.IOException{
        for(String[] side:samples)for(String path:side){
            if(path==null||path.isEmpty())continue;
            String uri=path.startsWith("file:")?path:android.net.Uri.fromFile(new File(path)).toString();
            if(uri.startsWith(prefix))throw new java.io.IOException("Remove this song from the DJ sampler first.");
        }
        java.util.function.Predicate<MediaItem> inside=item->item!=null&&item.localConfiguration!=null
            &&item.localConfiguration.uri.toString().startsWith(prefix);
        for(int n=0;n<decks.length;n++){
            if(!inside.test(decks[n].getCurrentMediaItem()))continue;
            if(n<2){notificationResume[n]=false;auto(false);}
            decks[n].pause();
            if(scratch!=null)scratch.invalidate(n);
        }
        retireOfflineFiles(inside,uri->uri.startsWith(prefix));
    }

    private Set<String> retireOfflineFiles(java.util.function.Predicate<MediaItem> rejected,
                                           java.util.function.Predicate<String> matches){
        Set<String> busy=new HashSet<>();int before=0;
        for(int n=0;n<Math.min(nextAuto,autoQueue.size());n++)if(rejected.test(autoQueue.get(n)))before++;
        autoQueue.removeIf(rejected);autoSource.removeIf(rejected);nextAuto=Math.max(0,nextAuto-before);
        for(int n=0;n<decks.length;n++){
            MediaItem item=decks[n].getCurrentMediaItem();
            if(rejected.test(item)){if(active(n)||mixing&&n<2)busy.add(item.localConfiguration.uri.toString());else{cancelSectionLoop(n);if(scratch!=null)scratch.invalidate(n);decks[n].stop();decks[n].clearMediaItems();}}
            if(rejected.test(staged[n]))staged[n]=null;
        }
        for(String[] side:samples)for(String path:side)if(path!=null&&!path.isEmpty()){String uri=path.startsWith("file:")?path:android.net.Uri.fromFile(new File(path)).toString();if(matches.test(uri))busy.add(uri);}
        checkpoint();return busy;
    }
    static long cueIn(MediaItem item){return DjLogic.cueIn(item);}
    static long cueOut(MediaItem item,long duration){return DjLogic.cueOut(item,duration);}
    void fadeSeconds(int value){fadeSeconds=Math.max(1,Math.min(30,value));prefs.edit().putInt("fade-seconds",fadeSeconds).apply();}
    List<MediaItem> requestItems(){return new ArrayList<>(autoSource);}
    // Keep the existing add-on call signature; Remote needs an explicit result.
    void request(MediaItem item,int within){requestChecked(item,within);}
    boolean requestChecked(MediaItem item,int within){
        if(within<1||within>5){message="Choose 1–5 songs.";return false;}
        if(!PhoneSmartRules.matches(context,item,autoRules)){message="That song does not match this playlist's filters or is excluded.";return false;}
        if(requests.contains(item.mediaId)){message="That song is already requested.";return false;}
        int slot=requests.size()+1+(mixing?1:0);
        if(slot>within){message="That request window is full; wait for a song to play.";return false;}
        if(autoQueue.isEmpty())nextAuto=0;
        for(int i=nextAuto;i<autoQueue.size();i++)if(autoQueue.get(i).mediaId.equals(item.mediaId)){autoQueue.remove(i);break;}
        autoQueue.add(Math.min(autoQueue.size(),nextAuto+requests.size()),item);requests.add(item.mediaId);plannedAuto=-1;
        message="Requested "+item.mediaMetadata.title+" within "+slot+" songs.";
        return true;
    }

    String title(int deck){MediaItem item=decks[deck].getCurrentMediaItem();return item==null?"No track loaded":String.valueOf(item.mediaMetadata.title);}
    boolean active(int deck){return scratch!=null&&scratch.busy(deck)||decks[deck].getPlayWhenReady()&&decks[deck].getPlaybackState()!=Player.STATE_ENDED;}
    void load(int deck,MediaItem item,long position) {
        try{LibraryOffline.requireCurrent(context,Collections.singletonList(item));}catch(Exception unavailable){message=unavailable.getMessage();return;}
        if(active(deck)||(deck<2&&mixing)) {staged[deck]=item;stagedPosition[deck]=position;message="Replacement staged. Stop this deck, then Apply staged track.";return;}
        if(scratch!=null)scratch.invalidate(deck);
        cancelSectionLoop(deck);
        decks[deck].setPlaybackParameters(PlaybackParameters.DEFAULT);
        loadedEntry[deck]=Math.max(cueIn(item),position);loadedStyleRevision[deck]=styleRevision;decks[deck].setMediaItem(item,loadedEntry[deck]);decks[deck].prepare();decks[deck].pause();staged[deck]=null;checkpoint();message="Track prepared; press Play when ready.";
    }
    void apply(int deck){if(staged[deck]!=null&&!active(deck)){MediaItem item=staged[deck];long position=stagedPosition[deck];load(deck,item,position);}}
    void play(int deck){if(deck<2&&notificationPauseAt!=0){playFromNotification(deck);return;}if(scratch!=null&&scratch.busy(deck)){message="Release the vinyl before changing transport.";return;}if(decks[deck].getCurrentMediaItem()==null){message="Load a song first.";return;}if(deck<2&&manager.requestAudioFocus(focus)!=AudioManager.AUDIOFOCUS_REQUEST_GRANTED){message="Audio focus unavailable.";return;}if(decks[deck].getPlaybackState()==Player.STATE_IDLE)decks[deck].prepare();if(decks[deck].getPlaybackState()==Player.STATE_ENDED)decks[deck].seekTo(cueIn(decks[deck].getCurrentMediaItem()));decks[deck].play();}
    void pause(int deck){if(scratch!=null)scratch.end(deck,false);decks[deck].pause();}
    void stop(int deck){cancelSectionLoop(deck);if(scratch!=null)scratch.invalidate(deck);if(deck<2)cancelMix();decks[deck].pause();decks[deck].seekTo(cueIn(decks[deck].getCurrentMediaItem()));}
    void seek(int deck,long value){if(scratch!=null)scratch.invalidate(deck);decks[deck].seekTo(Math.max(0,value));checkpoint();}
    void setFader(float value){int previousNotificationDeck=notificationDeck();boolean remoteChanged=remoteMaster!=master||remoteFader!=Math.max(0,Math.min(1,value));remoteMaster=master;remoteFader=Math.max(0,Math.min(1,value));if(Math.max(0,Math.min(1,value))!=fader)PlaybackService.phoneControlChanged();if(ownedSamples!=null)ownedSamples.master(master);fader=Math.max(0,Math.min(1,value));decks[0].setVolume((float)Math.cos(fader*Math.PI/2)*master);decks[1].setVolume((float)Math.sin(fader*Math.PI/2)*master);if(scratch!=null){scratch.gain(0,decks[0].getVolume());scratch.gain(1,decks[1].getVolume());}if(remoteChanged)PlaybackService.phoneStateChanged();if(previousNotificationDeck!=notificationDeck())PlaybackService.djNotificationChanged();}
    void cancelMix(){if(mixing&&mixReportStarted)mixReports.end(decks[mixOutgoing].getCurrentMediaItem(),decks[mixOutgoing].getCurrentPosition(),false);mixReportStarted=false;mixing=false;handler.removeCallbacks(mixTick);}
    void flagLastMix(String reason){message=mixReports.flag(reason)?"Mix flag queued":mixReports.reports.ready()&&!mixReports.hasHistory()?"No mix has been recorded yet":mixReports.reports.status();}
    boolean mixing(){return mixing;}
    void mixNext(){
        if(scratch!=null&&scratch.any()){message="Release the vinyl before starting a mix.";return;}
        if(mixing){cancelMix();message="Automatic crossfade cancelled.";return;}
        mixOutgoing=fader<.5?0:1;int next=1-mixOutgoing;
        if(auto){
            if(nextAuto>=autoQueue.size()&&!refillAuto()){message="No next song available in this playlist.";return;}
            planAuto(mixOutgoing,next);
            if(!auto)return;
            if(!prepareAutoDeck(next))return;
        }
        if(decks[next].getCurrentMediaItem()==null){message="Load the other deck before mixing.";return;}
        beginMixTo(mixOutgoing,next);
    }
    private void beginMixTo(int outgoing,int next){
        if(auto&&!contentAllowed(decks[next].getCurrentMediaItem())){auto=false;handler.removeCallbacks(autoTick);PlaybackService.phoneStateChanged();message="Auto Mix stopped: the incoming song changed content status; current deck retained.";return;}
        if(auto&&PhoneSongIdentity.same(decks[outgoing].getCurrentMediaItem(),decks[next].getCurrentMediaItem())){message="Auto Mix skipped the same song; current deck retained.";return;}
        mixOutgoing=outgoing;mixReportStarted=false;reportStyle=mixStyle();reportAutomatic=auto;
        if(auto)decks[next].setPlaybackParameters(new PlaybackParameters(DjLogic.tempoRatio(decks[mixOutgoing].getCurrentMediaItem(),decks[next].getCurrentMediaItem(),decks[mixOutgoing].getPlaybackParameters().speed),1));
        play(next);if(!active(next))return;mixFrom=fader;mixTo=next;mixStarted=0;mixWaitingSince=SystemClock.uptimeMillis();mixing=true;
        if(auto&&nextAuto<autoQueue.size()&&autoQueue.get(nextAuto).mediaId.equals(decks[next].getCurrentMediaItem().mediaId)){requests.remove(autoQueue.get(nextAuto).mediaId);rememberAuto(autoQueue.get(nextAuto));nextAuto++;}
        handler.post(mixTick);
    }
    /** Explicit Remote next/mix uses the same prepared deck transition and queue cursor. */
    boolean remoteMixNext(){
        if((scratch!=null&&scratch.any())||mixing){message="Finish the current scratch or mix before requesting the next song.";return false;}
        int outgoing=fader<.5?0:1,other=1-outgoing;if(active(other)){message="The other main deck is already playing.";return false;}
        if(auto){mixNext();return mixing;}
        int queued=nextAuto;MediaItem current=decks[outgoing].getCurrentMediaItem();
        while(queued<autoQueue.size()&&PhoneSongIdentity.same(autoQueue.get(queued),current))queued++;
        if(queued<autoQueue.size()){MediaItem next=autoQueue.get(queued);load(other,next,DjLogic.entry(next,autoRules));if(decks[other].getCurrentMediaItem()==null||!next.mediaId.equals(decks[other].getCurrentMediaItem().mediaId))return false;}
        else if(!autoQueue.isEmpty()||decks[other].getCurrentMediaItem()==null){message="No next song is available.";return false;}
        mixNext();if(mixing&&queued<autoQueue.size())nextAuto=queued+1;return mixing;
    }
    private void advanceMix(){
        if(!mixing||closed)return;
        int incoming=1-mixOutgoing;
        if(auto&&contentNeedsCheck){
            contentNeedsCheck=false;
            if(!contentAllowed(decks[incoming].getCurrentMediaItem())){cancelMix();pause(incoming);setFader(mixOutgoing);contentNeedsCheck=true;message="Incoming song no longer meets the content setting; current deck retained.";return;}
        }
        if(!decks[incoming].isPlaying()){if(decks[incoming].getPlayerError()!=null||decks[incoming].getPlaybackState()==Player.STATE_ENDED||SystemClock.uptimeMillis()-mixWaitingSince>15000){cancelMix();decks[incoming].pause();message="Could not prepare the next song; current deck retained.";}else handler.postDelayed(mixTick,30);return;}
        if(mixStarted==0){mixStarted=SystemClock.uptimeMillis();long incomingDuration=decks[incoming].getDuration(),outgoingRemaining=decks[mixOutgoing].getDuration()-decks[mixOutgoing].getCurrentPosition();mixDuration=(long)(SharedDjLogic.fade(fadeSeconds,outgoingRemaining>0?outgoingRemaining/1000.:Double.NaN)*1000);if(incomingDuration>0)mixDuration=Math.min(mixDuration,Math.max(250,incomingDuration-decks[incoming].getCurrentPosition()-100));if(outgoingRemaining>0)mixDuration=Math.min(mixDuration,Math.max(250,outgoingRemaining));}float progress=Math.min(1,(SystemClock.uptimeMillis()-mixStarted)/(float)mixDuration);
        setFader(mixFrom+(mixTo-mixFrom)*progress);
        if(!mixReportStarted&&decks[incoming].getVolume()>0&&progress>0){mixReportStarted=true;String error=mixReports.begin(decks[mixOutgoing].getCurrentMediaItem(),decks[incoming].getCurrentMediaItem(),decks[mixOutgoing].getCurrentPosition(),decks[incoming].getCurrentPosition(),reportStyle,master,reportAutomatic,reportSelectionRevision==styleRevision&&decks[mixOutgoing].getCurrentMediaItem()!=null&&reportSelectionOutgoing.equals(decks[mixOutgoing].getCurrentMediaItem().mediaId)?reportSelection:null,mixOutgoing,incoming);if(error!=null)message=error;}
        if(progress>=1){if(mixReportStarted)mixReports.end(decks[mixOutgoing].getCurrentMediaItem(),decks[mixOutgoing].getCurrentPosition(),true);mixReportStarted=false;decks[mixOutgoing].pause();mixing=false;message="Mix complete.";}else handler.postDelayed(mixTick,30);
    }
    void dislike(int deck){
        MediaItem item=decks[deck].getCurrentMediaItem();
        if(item==null){message="Load a song first.";return;}
        if(scratch!=null&&scratch.any()){message="Release the vinyl before using Dislike.";return;}
        try{PhonePlaylistDislike.save(context,autoRules,item);}catch(Exception error){message=error.getMessage();return;}
        if(mixing)cancelMix();
        String key=PhonePlaylistDislike.serverKey(item);
        java.util.function.Predicate<MediaItem> rejected=value->item.mediaId.equals(value.mediaId)||!key.isEmpty()&&key.equals(PhonePlaylistDislike.serverKey(value));
        int removedBefore=0;for(int n=0;n<nextAuto&&n<autoQueue.size();n++)if(rejected.test(autoQueue.get(n)))removedBefore++;
        autoQueue.removeIf(rejected);autoSource.removeIf(rejected);nextAuto=Math.max(0,nextAuto-removedBefore);plannedAuto=-1;requests.remove(item.mediaId);
        int other=1-deck;
        boolean live=active(deck)&&(!active(other)||deck==(fader<.5?0:1));
        int target=live?other:deck;MediaItem outgoing=live?item:decks[other].getCurrentMediaItem();
        if(!live||!active(other)){
            if(nextAuto>=autoQueue.size())refillAuto();
            List<MediaItem> pending=new ArrayList<>(autoQueue.subList(Math.min(nextAuto,autoQueue.size()),autoQueue.size()));
            pending.removeIf(value->!contentAllowed(value));
            MediaItem replacement=DjLogic.replacement(context,outgoing,pending,autoRules,recentAutoItems,loadedAutoItems(target));
            if(replacement==null&&!autoRules.optString("fallback","relax_recent").equals("stop"))replacement=DjLogic.replacement(context,outgoing,pending,autoRules,Collections.emptyList(),loadedAutoItems(target));
            if(replacement==null){if(!live){pause(target);decks[target].clearMediaItems();checkpoint();}message="Removed from this playlist. No eligible replacement is available.";return;}
            int index=autoQueue.indexOf(replacement);autoQueue.remove(index);autoQueue.add(nextAuto,replacement);
            pause(target);load(target,replacement,DjLogic.entry(replacement,autoRules));
            if(decks[target].getCurrentMediaItem()==null||!replacement.mediaId.equals(decks[target].getCurrentMediaItem().mediaId)){message="Removed from this playlist; the replacement could not be loaded.";return;}
        }
        if(!live){message="Removed from this playlist · replacement ready.";return;}
        if(!active(other)){setFader(deck);if(!remoteMixNext()){message="Removed from this playlist; current audio kept because the replacement could not start.";return;}}
        else{beginMixTo(deck,other);if(!mixing){message="Removed from this playlist; the next mix could not start.";return;}}
        message="Removed from this playlist · mixing next.";
    }
    boolean queue(List<MediaItem> items,JSONObject rules){
        final JSONObject copied;
        try{copied=rules==null?new JSONObject():new JSONObject(rules.toString());}
        catch(Exception error){message="Could not read playlist rules; current playback was kept.";return false;}
        if(!queue(items))return false;
        autoRules=copied;refreshPlaylistMembership();return true;
    }
    boolean queue(List<MediaItem> items){
        try{LibraryOffline.requireCurrent(context,items);}catch(Exception unavailable){message=unavailable.getMessage();return false;}
        notificationPauseAt=0;java.util.Arrays.fill(notificationResume,false);
        liveStyleOverride=false;plannedAuto=-1;styleRevision++;
        autoRules=new JSONObject();playlistMembership=null;membershipBound=false;autoSource.clear();autoSource.addAll(items);autoStreamed=items.stream().anyMatch(item->{android.net.Uri uri=item.localConfiguration==null?null:item.localConfiguration.uri;return PrivateLibraryPlayback.owns(item)||uri!=null&&("https".equals(uri.getScheme())||"http".equals(uri.getScheme()));});recentAuto.clear();recentAutoItems.clear();auto=false;cancelMix();handler.removeCallbacks(autoTick);autoQueue.clear();requests.clear();autoQueue.addAll(items);nextAuto=0;message="Loaded "+items.size()+" songs for Auto DJ. Press Start Auto DJ.";return true;
    }
    /** Explicit playlist playback, unlike staging a queue or loading a manual deck. */
    boolean startPlaylist(List<MediaItem> items,JSONObject rules){
        if(items.isEmpty()){message="This playlist has no available songs; current playback was kept.";return false;}
        if(scratch!=null&&scratch.any()){message="Release the vinyl before starting this playlist.";return false;}
        if(!queue(items,rules))return false;
        // Keep the audible main deck when handing an existing mix over to Auto Mix.
        if(active(0)&&active(1))pause(fader<.5?1:0);
        auto(true);return auto;
    }
    void auto(boolean enabled){
        if(enabled&&scratch!=null&&scratch.any()){message="Release the vinyl before enabling Auto Mix.";return;}
        if(!enabled){boolean changed=auto;auto=false;if(changed)PlaybackService.phoneStateChanged();cancelMix();handler.removeCallbacks(autoTick);message="Auto DJ off; current playback retained.";return;}
        if(active(0)&&active(1)){message="Stop one main deck before starting Auto DJ.";return;}
        autoQueue.removeIf(item->!contentAllowed(item));
        if(autoQueue.isEmpty()){message="No songs meet this playlist's content setting; current decks retained.";return;}
        decks[0].setRepeatMode(Player.REPEAT_MODE_OFF);decks[1].setRepeatMode(Player.REPEAT_MODE_OFF);
        int current=active(1)?1:0;setFader(current);
        if(!active(current)){load(current,autoQueue.get(0),DjLogic.entry(autoQueue.get(0),autoRules));play(current);rememberAuto(autoQueue.get(0));nextAuto=1;}else{nextAuto=0;MediaItem loaded=decks[current].getCurrentMediaItem();for(int i=0;i<autoQueue.size();i++)if(loaded!=null&&loaded.mediaId.equals(autoQueue.get(i).mediaId)){nextAuto=i+1;break;}}
        if(!active(current)){message="Could not start playback; Auto DJ remains off.";return;}
        auto=true;PlaybackService.phoneStateChanged();handler.post(autoTick);message="Auto DJ running.";
    }
    private void advanceAuto(){
        if(!auto||closed)return;
        if(scratch!=null&&scratch.any()){handler.postDelayed(autoTick,200);return;}
        if(contentNeedsCheck&&!mixing){
            int live=fader<.5?0:1;
            contentNeedsCheck=false;
            if(!contentAllowed(decks[live].getCurrentMediaItem())){
                mixNext();
                if(!mixing){auto=false;handler.removeCallbacks(autoTick);PlaybackService.phoneStateChanged();message="Marked on the server. No eligible next song could start; current deck retained.";return;}
                message="Content setting changed · mixing to the next eligible song.";
            }
        }
        if(!mixing){int current=fader<.5?0:1,other=1-current;
            if(sectionLoops[current]!=null){handler.postDelayed(autoTick,200);return;}
            if(nextAuto>=autoQueue.size()&&!refillAuto()){if(!active(current)){auto=false;message="Playlist finished.";}else handler.postDelayed(autoTick,200);return;}
            planAuto(current,other);
            if(!auto)return;
            if(!prepareAutoDeck(other))return;
            long duration=PhoneMixSections.exit(preparation(decks[current].getCurrentMediaItem()),autoRules,loadedEntry[current],cueOut(decks[current].getCurrentMediaItem(),decks[current].getDuration()),fadeSeconds*decks[current].getPlaybackParameters().speed);if(duration>0&&duration-decks[current].getCurrentPosition()<=fadeSeconds*1000L*decks[current].getPlaybackParameters().speed){mixNext();}
            else if(decks[current].getPlaybackState()==Player.STATE_ENDED){mixNext();}
        }
        if(auto)handler.postDelayed(autoTick,200);
    }
    void mode(int side,boolean cue){cueMode[side]=cue;prefs.edit().putBoolean("cue-"+side,cue).apply();}
    void collapse(int side){collapsed[side]=!collapsed[side];prefs.edit().putBoolean("collapsed-"+side,collapsed[side]).apply();}
    void destination(int deck){destination=deck;prefs.edit().putInt("destination",deck).apply();}
    void cueVolume(int side,float volume){decks[side+2].setVolume(volume);if(scratch!=null)scratch.gain(side+2,volume);prefs.edit().putFloat("cue-volume-"+side,volume).apply();}
    boolean mixerSettingsBusy(){
        if(auto||mixing||(scratch!=null&&scratch.any()))return true;
        for(ExoPlayer deck:decks)if(deck.getPlayWhenReady()||deck.isPlaying())return true;
        return samplerPadsBusy();
    }
    boolean samplerPadsBusy(){
        // Owned IDs remain useful after completion. SoundPool has no completion callback;
        // its conservative IDs can be explicitly cleared by the pads-only settings action.
        if(ownedSamples!=null)return ownedSamples.active();
        for(int[] side:streams)for(int stream:side)if(stream!=0)return true;
        return false;
    }
    void stopSamplerPads(){for(int side=0;side<2;side++)for(int pad=0;pad<9;pad++)stopPad(side,pad);}
    boolean samplesActive(){return ownedSamples!=null&&ownedSamples.active();}
    private int loadSample(String path){return ownedSamples!=null?ownedSamples.load(path):pool.load(path,1);}
    private void unloadSample(int id){if(ownedSamples!=null)ownedSamples.unload(id);else pool.unload(id);}
    private int playSample(int id,float volume,boolean loop){
        if(ownedSamples!=null){
            try{return ownedSamples.play(id,volume,loop);}
            catch(java.io.IOException unavailable){message="Cannot play pad: "+unavailable.getMessage();return 0;}
        }
        return pool.play(id,volume,volume,1,loop?-1:0,1);
    }
    private void stopSample(int id){if(ownedSamples!=null)ownedSamples.stop(id);else pool.stop(id);}
    private void volumeSample(int id,float volume){if(ownedSamples!=null)ownedSamples.volume(id,volume);else pool.setVolume(id,volume,volume);}
    private void loopSample(int id,boolean loop){if(ownedSamples!=null)ownedSamples.loop(id,loop);else pool.setLoop(id,loop?-1:0);}
    void sampleVolume(int side,float volume){samplerVolume[side]=volume;prefs.edit().putFloat("sample-volume-"+side,volume).apply();for(int stream:streams[side])if(stream!=0)volumeSample(stream,volume);}
    void assign(int side,int pad,String path,String name){
        assign(side,pad,path,name,loops[side][pad]);
    }
    void assign(int side,int pad,String path,String name,boolean loop){
        SamplerStore.save(prefs,side,pad,path,name,loop);
        stopPad(side,pad);int old=sampleIds[side][pad];if(old!=0){unloadSample(old);ready.remove(old);}
        samples[side][pad]=path;names[side][pad]=name;loops[side][pad]=loop;sampleIds[side][pad]=loadSample(path);message="Effect assigned. Tap its pad to play.";
    }
    void rename(int side,int pad,String name){SamplerStore.save(prefs,side,pad,samples[side][pad],name,loops[side][pad]);names[side][pad]=name;}
    void trigger(int side,int pad){int id=sampleIds[side][pad];if(!ready.contains(id)){message="Load a short effect first, or wait for decoding.";return;}PlaybackService.claimDj();stopPad(side,pad);streams[side][pad]=playSample(id,samplerVolume[side],loops[side][pad]);}
    boolean playerRepeats(){return autoRules.optBoolean("smart")&&!autoRules.optString("fallback","relax_recent").equals("stop");}
    long playerPosition(){return decks[fader<.5?0:1].getCurrentPosition();}
    List<MediaItem> playerQueue(){
        List<MediaItem> result=new ArrayList<>();MediaItem current=decks[fader<.5?0:1].getCurrentMediaItem();
        if(current!=null)result.add(current);
        for(int i=nextAuto;i<autoQueue.size();i++){MediaItem item=autoQueue.get(i);if(i!=nextAuto||current==null||!item.mediaId.equals(current.mediaId))result.add(item);}
        if(playerRepeats())for(MediaItem item:autoSource){boolean included=false;for(MediaItem existing:result)if(existing.mediaId.equals(item.mediaId)){included=true;break;}if(!included)result.add(item);}
        return result;
    }
    void pauseForPlayer(){notificationPauseAt=0;java.util.Arrays.fill(notificationResume,false);if(scratch!=null)scratch.pauseAll();auto(false);for(ExoPlayer deck:decks)deck.pause();for(int side=0;side<2;side++)for(int pad=0;pad<9;pad++)stopPad(side,pad);}
    void stopPad(int side,int pad){if(streams[side][pad]!=0)stopSample(streams[side][pad]);streams[side][pad]=0;}
    void clearPad(int side,int pad){SamplerStore.clear(prefs,side,pad);stopPad(side,pad);unloadSample(sampleIds[side][pad]);ready.remove(sampleIds[side][pad]);sampleIds[side][pad]=0;samples[side][pad]="";names[side][pad]="PAD "+(pad+1);}
    void loop(int side,int pad,boolean value){SamplerStore.save(prefs,side,pad,samples[side][pad],names[side][pad],value);loops[side][pad]=value;if(streams[side][pad]!=0)loopSample(streams[side][pad],value);}
    void pauseAll(){notificationPauseAt=0;java.util.Arrays.fill(notificationResume,false);if(scratch!=null)scratch.pauseAll();auto=false;handler.removeCallbacks(autoTick);cancelMix();for(ExoPlayer deck:decks)deck.pause();for(int s=0;s<2;s++)for(int p=0;p<9;p++)stopPad(s,p);}
    void prepareScratch(){if(scratch!=null)for(int deck=0;deck<4;deck++)scratch.prepare(deck);}
    boolean beginScratch(int deck){if(scratch==null)return false;if(!scratch.ready(deck))return scratch.begin(deck);if(manager.requestAudioFocus(focus)!=AudioManager.AUDIOFOCUS_REQUEST_GRANTED){message="Audio focus unavailable. Current playback was not changed.";return false;}if(!scratch.begin(deck))return false;cancelMix();return true;}
    long scratchToken(int deck){return scratch==null?0:scratch.token(deck);}
    void dragScratch(int deck,long token,double seconds){if(scratch!=null)scratch.drag(deck,token,seconds,System.nanoTime());}
    void endScratch(int deck,long token,boolean resume){if(scratch!=null)scratch.end(deck,token,resume);}
    void cancelScratches(){if(scratch!=null)scratch.pauseAll();}
    void releaseScratches(){if(scratch!=null)scratch.releaseAll();}
    long scratchPosition(int deck){return scratch==null?decks[deck].getCurrentPosition():scratch.position(deck);}
    void checkpoint(){SharedPreferences.Editor edit=prefs.edit();for(int i=0;i<4;i++){MediaItem item=decks[i].getCurrentMediaItem();if(item!=null&&item.localConfiguration!=null)edit.putString("prepared-uri-"+i,item.localConfiguration.uri.toString()).putString("prepared-title-"+i,String.valueOf(item.mediaMetadata.title)).putString("prepared-id-"+i,item.mediaId).putLong("prepared-position-"+i,decks[i].getCurrentPosition()).putString("prepared-metadata-"+i,preparation(item).toString());else edit.remove("prepared-uri-"+i).remove("prepared-title-"+i).remove("prepared-id-"+i).remove("prepared-position-"+i);}edit.apply();}
    void close(PlaybackService service){closed=true;PlaylistSync.unlisten(playlistChanged);context.getSharedPreferences("phone-playlists",0).unregisterOnSharedPreferenceChangeListener(playlistDraftChanged);if(contentWork!=null)contentWork.cancel(true);Arrays.fill(pendingContent,null);for(int deck=0;deck<4;deck++)cancelSectionLoop(deck);if(scratch!=null)scratch.close();pauseAll();checkpoint();manager.abandonAudioFocusRequest(focus);for(MediaSession session:sessions){service.removeSession(session);session.release();}for(ExoPlayer deck:decks)deck.release();if(pool!=null)pool.release();if(ownedSamples!=null)ownedSamples.close();mixReports.close();}
}
