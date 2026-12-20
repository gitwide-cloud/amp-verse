package cloud.gitwide.ampverse;

import android.app.Activity;
import android.content.ComponentName;
import android.content.Intent;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.view.View;
import android.widget.*;
import androidx.media3.common.C;
import androidx.media3.common.MediaItem;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.Player;
import androidx.media3.session.MediaController;
import androidx.media3.session.SessionToken;
import com.google.common.util.concurrent.ListenableFuture;
import org.json.JSONObject;
import org.json.JSONArray;
import java.io.*;
import java.util.*;
import java.util.concurrent.Executors;

@androidx.annotation.OptIn(markerClass = androidx.media3.common.util.UnstableApi.class)
public final class MainActivity extends Activity {
    private MediaController player;
    private Intent pendingExternalAudio;
    private boolean openingExternalAudio;
    private CastPanel castPanel;
    private DjPanel djPanel;
    private RemotePanel remotePanel;
    private int effectSide, effectPad;
    private ListenableFuture<MediaController> connection;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    private LinearLayout root, page;
    private ScrollView moduleScroll,queueScroll;
    private final Map<String,Integer> scrollPositions=new HashMap<>();
    private String renderedKey="";
    private TextView title, clock, durationLabel, details, status, playbackContext;
    private String deviceMode="AMP Cast";
    private ImageView artwork;
    private final List<TextView> playerRows = new ArrayList<>();
    private final List<View> transportButtons = new ArrayList<>();
    private String artworkKey = "";
    private byte[] displayedArtwork;
    private SeekBar seek;
    private Button play, shuffleButton, repeatButton;
    private String libraryFolder="";
    private String libraryFacet="",libraryValue="";
    private boolean library, dragging, importing;
    private String module = "AMP Player";
    private PodcastsPanel podcastsPanel;
    private Appearance appearance;
    private int queueLimit=100;
    private String musicQuery="";
    private String libraryTab="Music";
    private PhoneContentReview contentReview;
    private int bg, panel, text, muted, accent;
    private String message = "";
    private final Runnable tick = new Runnable() { public void run() { AppUpdate.installPending(MainActivity.this);refresh(); handler.postDelayed(this, 500); } };
    @Override public void onCreate(Bundle state) {DeviceKey.init(this);
        super.onCreate(state);
        String sharingLink = PlaylistSharingUi.incomingLink(getIntent());
        if(sharingLink==null&&!ExternalAudio.accepts(getIntent())&&TvDeckActivity.television(this)&&!getIntent().getBooleanExtra("phone-ui",false)){startActivity(new Intent(this,TvDeckActivity.class).putExtra("module",getIntent().getStringExtra("module")));finish();return;}
        try{CatalogStore.migrate(this);}catch(Exception error){message=PlainError.message(error);}
        prefs = getSharedPreferences("settings", MODE_PRIVATE);
        if (state != null) { module=state.getString("module","AMP Player"); library=module.equals("AMP Library");libraryTab=state.getString("libraryTab","Songs");libraryFolder=state.getString("libraryFolder","");effectSide=state.getInt("effectSide",0);effectPad=state.getInt("effectPad",0); }
        if(state==null&&getIntent().hasExtra("module")){module=getIntent().getStringExtra("module");library=module.equals("AMP Library");}
        if(getIntent().hasExtra("library_tab")){String requested=getIntent().getStringExtra("library_tab");if(Arrays.asList("Songs","Folders","Playlists","Offline","Music","Devices","Analyze","Tools").contains(requested))libraryTab=requested;}
        if(module.equals("AMP Cast")||module.equals("AMP Remote"))deviceMode=module;
        if(state!=null){Bundle positions=state.getBundle("scroll-positions");if(positions!=null)for(String key:positions.keySet())scrollPositions.put(key,positions.getInt(key));}
        boolean openLab=module.equals("AMP Lab")&&Modules.embedded("lab");if(openLab)module="AMP Player";
        if(state==null)pendingExternalAudio=ExternalAudio.accepts(getIntent())?getIntent():null;
        else pendingExternalAudio=state.getParcelable("external-audio");
        draw();if(openLab)handler.post(()->selectModule("AMP Lab"));
        if(sharingLink!=null && state==null)handler.post(()->showSharingLink(sharingLink));
        else if(getIntent().getBooleanExtra(LiveJoinPanel.OPEN_REQUESTS,false))handler.post(()->LiveJoinPanel.show(this));
        else if(getIntent().getBooleanExtra(PlaylistSharingUi.OPEN_REQUESTS,false))handler.post(()->PlaylistSharingUi.requests(this));
        else if(getIntent().getBooleanExtra("music-setup",false))handler.post(()->showSetup(false));
        else if(state==null&&pendingExternalAudio==null&&FirstRunSetup.needed(this)&&!alreadySetUp())handler.post(()->showSetup(true));
    }
    /** Existing installs that already use a server skip the first-run questions. */
    private boolean alreadySetUp(){try{if(PlaylistSync.enabled(this)){getSharedPreferences(OfflineStorage.PREFS,0).edit().putBoolean("done",true).apply();return true;}}catch(Exception ignored){}return false;}
    private void showSetup(boolean firstRun){
        if(isFinishing())return;
        FirstRunSetup.show(this,new FirstRunSetup.Actions(){
            public void chooseServer(){PlaylistSyncUi.chooseServer(MainActivity.this);}
            public void pickPhoneFolder(){scanFolder();}
            public void openOffline(){libraryTab="Devices";selectModule("AMP Library");}
        },firstRun);
    }
    private void showSharingLink(String link) {
        if (isFinishing() || isDestroyed()) return;
        libraryTab = "Playlists";
        selectModule("AMP Library");
        PlaylistSharingUi.openLink(this, link);
    }
    @Override protected void onNewIntent(Intent intent){super.onNewIntent(intent);setIntent(intent);String link=PlaylistSharingUi.incomingLink(intent);if(link!=null){handler.post(()->showSharingLink(link));return;}if(intent.getBooleanExtra(LiveJoinPanel.OPEN_REQUESTS,false)){selectModule("AMP Cast");handler.post(()->LiveJoinPanel.show(this));return;}if(intent.getBooleanExtra(PlaylistSharingUi.OPEN_REQUESTS,false)){libraryTab="Playlists";selectModule("AMP Library");handler.post(()->PlaylistSharingUi.requests(this));return;}if(intent.getBooleanExtra("music-setup",false)){handler.post(()->showSetup(false));return;}if(ExternalAudio.accepts(intent)){pendingExternalAudio=intent;playExternalAudio();}else if(intent.hasExtra("module")){String requested=intent.getStringExtra("library_tab");if(Arrays.asList("Songs","Folders","Playlists","Offline").contains(requested))libraryTab=requested;selectModule(intent.getStringExtra("module"));}}
    @Override protected void onSaveInstanceState(Bundle state) { super.onSaveInstanceState(state);if(pendingExternalAudio!=null)state.putParcelable("external-audio",pendingExternalAudio);saveScroll();Bundle positions=new Bundle();for(Map.Entry<String,Integer> value:scrollPositions.entrySet())positions.putInt(value.getKey(),value.getValue());state.putBundle("scroll-positions",positions); state.putString("module", module);state.putString("libraryTab",libraryTab);state.putString("libraryFolder",libraryFolder);state.putInt("effectSide",effectSide);state.putInt("effectPad",effectPad); }
    @Override public void onStart() {
        super.onStart();
        connection = new MediaController.Builder(this, new SessionToken(this, new ComponentName(this, PlaybackService.class))).buildAsync();
        final ListenableFuture<MediaController> pending = connection;
        connection.addListener(() -> {
            if (connection != pending) return;
            try {
                player = pending.get();
                syncSavedLibrary();
                playExternalAudio();
                player.addListener(new Player.Listener() {
                    @Override public void onPlayerError(PlaybackException error) { message = isRadio()?"The stream stopped. Tap Listen to try again.":"Cannot play this file: " + error.getErrorCodeName(); if(castPanel!=null&&isRadio())castPanel.phoneFeedback(message);refresh(); }
                    @Override public void onMediaItemTransition(MediaItem item, int reason) { refresh(); }
                });
                draw();
            } catch (Exception error) { message = "Playback service unavailable: " + PlainError.message(error); refresh(); }
        }, getMainExecutor());
        handler.post(tick);
    }
    @Override public void onDestroy(){if(contentReview!=null)contentReview.close();super.onDestroy();}
    @Override public void onStop() {
        if(djPanel!=null)djPanel.engine.checkpoint();
        if(podcastsPanel!=null){podcastsPanel.close();podcastsPanel=null;}
        if(castPanel!=null){castPanel.close();castPanel=null;}
        if(remotePanel!=null){remotePanel.close();remotePanel=null;}
        handler.removeCallbacks(tick);
        if (connection != null) MediaController.releaseFuture(connection);
        connection = null;
        player = null;
        super.onStop();
    }
    private int dp(int n) { return (int)(n * getResources().getDisplayMetrics().density); }
    private TextView label(String value, int size, int color) {
        TextView view = new TextView(this); view.setText(value); view.setTextSize(size); view.setTextColor(color); view.setPadding(0, dp(3), 0, dp(3)); return view;
    }
    private LinearLayout card() {
        LinearLayout view = new LinearLayout(this); view.setOrientation(LinearLayout.VERTICAL); view.setPadding(dp(12),dp(10),dp(12),dp(10));view.setBackground(Chrome.panel(appearance,false));
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);params.setMargins(0,dp(8),0,0);page.addView(view,params);return view;
    }
    private Button button(String caption,Runnable action) {
        Button view=new Button(this);view.setText(caption);view.setAllCaps(false);view.setTextSize(13);view.setMinHeight(dp(48));view.setMinimumHeight(dp(48));view.setMinWidth(dp(48));view.setMinimumWidth(dp(48));view.setPadding(dp(6),dp(4),dp(6),dp(4));
        view.setTextColor(Chrome.ink(appearance,false));view.setBackgroundTintList(null);view.setBackground(Chrome.button(appearance,false));view.setOnClickListener(v->action.run());return view;
    }
    private void rowButton(LinearLayout row,String caption,Runnable action) { LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(0,-2,1);params.setMargins(dp(1),dp(2),dp(1),dp(2));row.addView(button(caption,action),params); }
    private void dismissKeyboard(){
        View focus=getCurrentFocus();
        android.view.inputmethod.InputMethodManager keyboard=(android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE);
        if(focus!=null&&focus!=root){focus.clearFocus();keyboard.hideSoftInputFromWindow(focus.getWindowToken(),0);}
        if(root!=null){root.requestFocus();keyboard.hideSoftInputFromWindow(root.getWindowToken(),0);}
        if(android.os.Build.VERSION.SDK_INT>=30){android.view.WindowInsetsController controller=getWindow().getInsetsController();if(controller!=null)controller.hide(android.view.WindowInsets.Type.ime());}
    }
    private void settleNavigationKeyboard(){
        final LinearLayout destination=root;
        destination.post(()->{
            if(root!=destination)return;
            dismissKeyboard();
            destination.postOnAnimation(()->{
                // A deliberate tap on a new text field wins over this one-shot
                // navigation cleanup. Do not hide keyboards during normal typing.
                if(root==destination&&destination.isFocused())dismissKeyboard();
            });
        });
    }
    private void selectModule(String name) { dismissKeyboard();String feature=Modules.moduleId(name);if(feature!=null&&!Modules.embedded(feature)){Modules.open(this,feature);return;} if(name.equals("AMP Player"))PlaybackService.switchToPlayer();if(name.equals("AMP Lab")){startActivity(new Intent(this,cloud.gitwide.ampverse.lab.MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT));return;} module=name;if(name.equals("AMP Cast")||name.equals("AMP Remote"))deviceMode=name;library=name.equals("AMP Library");draw();settleNavigationKeyboard(); }
    private void openSettings(){startActivity(new Intent(this,SettingsActivity.class));}
    private void saveScroll(){if(moduleScroll!=null)scrollPositions.put(renderedKey,moduleScroll.getScrollY());if(queueScroll!=null)scrollPositions.put("player-queue",queueScroll.getScrollY());}
    private void draw() {
        String feature=Modules.moduleId(module);if(feature!=null&&!Modules.embedded(feature)){Modules.open(this,feature);module="AMP Player";library=false;}
        saveScroll();moduleScroll=null;queueScroll=null;renderedKey=module+":"+libraryTab;
        djPanel=null;
        if(podcastsPanel!=null){podcastsPanel.close();podcastsPanel=null;}
        if(remotePanel!=null){remotePanel.close();remotePanel=null;}
        if(castPanel!=null){castPanel.close();castPanel=null;}
        appearance=new Appearance(this);bg=appearance.background;panel=appearance.surface;text=appearance.text;muted=appearance.muted;accent=appearance.accent;
        title=null;clock=null;durationLabel=null;details=null;artwork=null;artworkKey="";displayedArtwork=null;playerRows.clear();transportButtons.clear();seek=null;play=null;status=null;shuffleButton=null;repeatButton=null;
        getWindow().setStatusBarColor(bg);getWindow().setNavigationBarColor(bg);getWindow().getDecorView().setSystemUiVisibility(Color.red(bg)>200?View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR:0);
        root=new LinearLayout(this);root.setFocusableInTouchMode(true);root.setDescendantFocusability(android.view.ViewGroup.FOCUS_BEFORE_DESCENDANTS);root.requestFocus();root.setOrientation(LinearLayout.VERTICAL);root.setBackgroundColor(bg);
        root.setOnApplyWindowInsetsListener((view,insets)->{view.setPadding(dp(10)+insets.getSystemWindowInsetLeft(),insets.getSystemWindowInsetTop(),dp(10)+insets.getSystemWindowInsetRight(),insets.getSystemWindowInsetBottom());return insets;});setContentView(root);
        LinearLayout header=new LinearLayout(this);header.setGravity(android.view.Gravity.CENTER_VERTICAL);
        Button brand=button("ϟ AMPϟVERSE",this::showModules);brand.setSingleLine(true);brand.setEllipsize(android.text.TextUtils.TruncateAt.END);
        android.text.SpannableString brandText=new android.text.SpannableString("ϟ AMPϟVERSE");brandText.setSpan(new android.text.style.ForegroundColorSpan(accent),5,6,android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);brand.setText(brandText);brand.setTag("module-menu");brand.setTextSize(17);brand.setCompoundDrawablesWithIntrinsicBounds(null,null,null,null);brand.setCompoundDrawablePadding(dp(4));brand.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);
        brand.setBackgroundColor(Color.TRANSPARENT);brand.setTextColor(text);brand.setTypeface(null,Typeface.BOLD_ITALIC);brand.setContentDescription("AMP Verse module dropdown");
        header.addView(brand,new LinearLayout.LayoutParams(0,dp(48),1));
        SpectrumView liveSpectrum=new SpectrumView(this,true);liveSpectrum.setTag("header-live-spectrum");header.addView(liveSpectrum,new LinearLayout.LayoutParams(dp(68),dp(32)));
        Button output=button("",this::castPhoneMaster);output.setCompoundDrawablesWithIntrinsicBounds(new NavIcon(this,"Cast",accent),null,null,null);output.setTag("cast-phone-master");output.setContentDescription("Cast this phone’s Player or DJ audio");header.addView(output,new LinearLayout.LayoutParams(dp(64),dp(48)));
        Button more=button("⋮",this::showModules);more.setTextSize(24);more.setContentDescription("More apps and settings");header.addView(more,new LinearLayout.LayoutParams(dp(48),dp(48)));root.addView(header);
        playbackContext=label("",12,muted);playbackContext.setSingleLine(true);playbackContext.setEllipsize(android.text.TextUtils.TruncateAt.END);playbackContext.setPadding(dp(8),dp(3),dp(8),dp(5));playbackContext.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);root.addView(playbackContext);if(module.equals("AMP Cast")||module.equals("AMP Remote"))playbackContext.setVisibility(View.GONE);
        if(module.equals("AMP Cast")||module.equals("AMP Remote")){LinearLayout deviceHeading=new LinearLayout(this);deviceHeading.setGravity(android.view.Gravity.CENTER_VERTICAL);TextView deviceTitle=label("Devices",22,text);deviceTitle.setCompoundDrawablesWithIntrinsicBounds(new NavIcon(this,"Devices",accent),null,null,null);deviceHeading.addView(deviceTitle,new LinearLayout.LayoutParams(0,-2,1));Button deviceSettings=button("⚙",this::openSettings);deviceSettings.setContentDescription("Device settings");deviceHeading.addView(deviceSettings,new LinearLayout.LayoutParams(dp(52),dp(52)));root.addView(deviceHeading);LinearLayout modes=new LinearLayout(this);String[] labels={"Listen & Cast","Remote Control"};String[] destinations={"AMP Cast","AMP Remote"};for(int i=0;i<2;i++){final String destination=destinations[i];boolean selected=module.equals(destination);Button mode=button(labels[i],()->selectModule(destination));mode.setTag(i==0?"nav-cast":"nav-remote");mode.setSelected(selected);mode.setTextColor(Chrome.ink(appearance,selected));mode.setBackground(Chrome.button(appearance,selected));modes.addView(mode,new LinearLayout.LayoutParams(0,dp(50),1));}root.addView(modes);}
        page=new LinearLayout(this);page.setOrientation(LinearLayout.VERTICAL);
        if(module.equals("AMP Player"))root.addView(page,new LinearLayout.LayoutParams(-1,0,1));
        else {moduleScroll=new ScrollView(this);root.addView(moduleScroll,new LinearLayout.LayoutParams(-1,0,1));moduleScroll.addView(page);final ScrollView current=moduleScroll;int offset=scrollPositions.getOrDefault(renderedKey,0);current.post(()->current.scrollTo(0,offset));}
        navigation();
        if(module.equals("AMP Player"))drawPlayer();
        else if(library)drawLibrary();
        else if(module.equals("AMP DJ")){
            DjEngine engine=PlaybackService.dj();
            if(engine==null){LinearLayout waiting=card();waiting.addView(label("Connecting to audio service…",16,text));}
            else {djPanel=new DjPanel(this,appearance,engine,new DjPanel.Host(){public void effect(int side,int pad){effectSide=side;effectPad=pad;startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("audio/*").addCategory(Intent.CATEGORY_OPENABLE),70);}public void beforeMainPlay(){if(player!=null)player.pause();}public void equalizer(){MainActivity.this.equalizer();}});page.addView(djPanel);View mixer=djPanel.compactMixer();if(mixer!=null)root.addView(mixer,root.getChildCount()-1,new LinearLayout.LayoutParams(-1,-2));}
        }else if(module.equals("AMP Remote")){
            remotePanel=new RemotePanel(this,appearance);page.addView(remotePanel);
        }else if(module.equals("AMP Cast")){
            root.addView(button("Listen together",()->LiveJoinPanel.show(this)));
            castPanel=new FullCastPanel(this,appearance,new CastPanel.Listener(){
                public boolean phoneRemoteEnabled(){return PlaybackService.phoneRemoteEnabled();}
                public boolean phoneRemoteAllowed(){return PlaybackService.phoneRemoteAllowed();}
                public boolean phoneRemoteHasPassword(){return PlaybackService.phoneRemoteHasPassword();}
                public String phoneRemoteControl(boolean enabled,String password){return PlaybackService.phoneRemoteControl(enabled,password);}
                public boolean phoneSending(){return PlaybackService.phoneSending();}
                public boolean phoneSenderAvailable(){return PlaybackService.phoneSenderAvailable();}
                public String phoneBroadcastStatus(){return PlaybackService.phoneBroadcastStatus();}
                public String startPhoneBroadcast(CastClient selected){return PlaybackService.startPhoneBroadcast(selected);}
                public void stopPhoneBroadcast(){PlaybackService.stopPhoneBroadcast();}
                public boolean phoneListening(){return PhoneListening.active(player,isRadio());}public void remote(){selectModule("AMP Remote");}public boolean playlistSyncAvailable(){return true;}public void playlistSync(CastClient selected){selected.withPrivateAuthorization((base,secret,server,library)->PlaylistSyncUi.authorize(MainActivity.this,base,secret,server,library));}
                public void listen(String url,String name){
                    if(player==null){message="Playback service is still connecting. Try Listen again.";castPanel.phoneFeedback(message);refresh();return;}
                    PlaybackService.switchToPlayer();player.setMediaItem(new MediaItem.Builder().setMediaId("amp-radio").setUri(url).setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setTitle(name).build()).build());
                    player.setRepeatMode(Player.REPEAT_MODE_OFF);player.setShuffleModeEnabled(false);player.prepare();player.play();message="Phone listening requested: "+name;castPanel.phoneFeedback(message);refresh();
                }
                public void playlist(java.util.List<MediaItem> items){if(player==null||items.isEmpty()){message="No offline songs available.";return;}player.setMediaItems(items);player.setRepeatMode(Player.REPEAT_MODE_OFF);player.prepare();player.play();message="Playing downloaded playlist";refresh();}
                public void stopListening(){if(player!=null&&(isRadio()||PrivateLibraryPlayback.owns(player.getCurrentMediaItem()))){PhoneListening.stop(player);message="Listening stopped on this phone.";}else message="This phone is already disconnected from the stream.";castPanel.phoneFeedback(message);refresh();}
            });page.addView(castPanel);
        }else if(module.equals("AMP Podcasts")){podcastsPanel=new PodcastsPanel(this,appearance);page.addView(podcastsPanel);
        }else{
            LinearLayout info=card();
            String detail=module.equals("AMP Remote")?"Connect to the desktop library, browse songs or playlists, listen on this phone, then Save offline for Cast. This Remote workflow is not implemented in this preview yet.":module.equals("AMP Lab")?"AMP Lab uses the existing MP3 Lab editor foundation on desktop. Android audio editing and preparation tools are not implemented yet.":"Use Cast to stream playlists or play audio on a speaker.";
            info.addView(label(detail,16,text));info.addView(button("Settings",this::openSettings));
        }
        status=label(message,12,muted);if(module.equals("AMP Player")&&page.getOrientation()==LinearLayout.HORIZONTAL)root.addView(status,root.getChildCount()-1);else page.addView(status);refresh();
    }
    private void showModules(){String[] choices={"AMP Player","AMP Library","AMP DJ","AMP Lab","AMP Cast","AMP Podcasts","AMP Remote","Add-ons and updates","Settings"};MenuSheet.list(this,"AMP Verse · "+BuildConfig.EDITION,choices,(d,n)->{if(n==7)Modules.show(this);else if(n==8)openSettings();else selectModule(choices[n]);});}
    @Override protected void onResume(){super.onResume();SharedPreferences updates=getSharedPreferences("updates",0);if(updates.getBoolean("permission_pending",false)&&getPackageManager().canRequestPackageInstalls())updates.edit().putBoolean("permission_pending",false).putBoolean("install",true).apply();AppUpdate.installPending(this);if(castPanel!=null)castPanel.resumeConnection();PlaylistSync.onForeground(this);Modules.installPending(this);Modules.resumeQueuedUpdates(this);}
    private void castPhoneMaster(){try{Class.forName("cloud.gitwide.ampverse.PhoneCastPicker").getMethod("show",android.app.Activity.class).invoke(null,this);}catch(ReflectiveOperationException error){new android.app.AlertDialog.Builder(this).setTitle("Cast your audio").setMessage("Install AMP Verse Full for live Google Cast, DLNA and AMP Verse output.").setPositiveButton("Add-ons and updates",(d,n)->Modules.show(this)).setNegativeButton("Close",null).show();}}
    private void audioOptions(){new android.app.AlertDialog.Builder(this).setTitle("Audio & devices").setMessage("Phone playback follows Android’s selected audio output. Cast sends audio from this phone to a speaker. Remote Control controls another device.").setItems(new String[]{"Bluetooth / phone audio settings","Listen & Cast · speakers and playlists","Remote Control · another computer","Audio settings · playback and casting"},(d,n)->{if(n==0)startActivity(new Intent(android.provider.Settings.ACTION_BLUETOOTH_SETTINGS));else if(n==3)openSettings();else selectModule(n==1?"AMP Cast":"AMP Remote");}).setNegativeButton("Close",null).show();}
    private void navigation(){LinearLayout navigation=new LinearLayout(this);navigation.setPadding(0,dp(4),0,dp(2));String[] names={"Player","Library","DJ","Devices"};for(String name:names){String destination=name.equals("Devices")?deviceMode:"AMP "+name;boolean selected=name.equals("Devices")?(module.equals("AMP Cast")||module.equals("AMP Remote")):module.equals(destination);Button tab=button(name,()->selectModule(destination));tab.setTextSize(12);tab.setSelected(selected);tab.setTextColor(Chrome.ink(appearance,selected));tab.setBackground(Chrome.button(appearance,selected));tab.setContentDescription("Open "+name);tab.setTag("nav-"+name.toLowerCase(Locale.ROOT));boolean shortWindow=getResources().getConfiguration().screenHeightDp<520;NavIcon icon=new NavIcon(this,name,selected?Color.BLACK:text);tab.setCompoundDrawablesWithIntrinsicBounds(shortWindow?icon:null,shortWindow?null:icon,null,null);tab.setCompoundDrawablePadding(dp(4));tab.setMinHeight(dp(shortWindow?48:62));LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(0,-2,1);params.setMargins(dp(2),0,dp(2),0);navigation.addView(tab,params);}root.addView(navigation);}
    private void playerOptions() {
        boolean shuffle = player != null && player.getShuffleModeEnabled();
        boolean repeat = player != null && player.getRepeatMode() == Player.REPEAT_MODE_ALL;
        List<String> choices = new ArrayList<>(Arrays.asList("Add music",
                "Shuffle · " + (shuffle ? "On" : "Off"), "Repeat queue · " + (repeat ? "On" : "Off")));
        Player queue = PlaybackService.player();
        MediaItem song = queue == null ? null : queue.getCurrentMediaItem();
        JSONObject source = playerPlaylist(song);
        if (source != null) choices.add("Dislike in this playlist");
        new android.app.AlertDialog.Builder(this).setTitle("Player options")
                .setItems(choices.toArray(new String[0]), (dialog, index) -> {
                    if (index == 0) addMusic();
                    else if (index == 3) confirmPlaylistDislike(song, source);
                    else if (player != null) {
                        if (index == 1) {
                            player.setShuffleModeEnabled(!shuffle);
                            prefs.edit().putBoolean("shuffle", !shuffle).apply();
                        } else {
                            player.setRepeatMode(repeat ? Player.REPEAT_MODE_OFF : Player.REPEAT_MODE_ALL);
                            prefs.edit().putBoolean("repeat", !repeat).apply();
                        }
                        refresh();
                    }
                }).setNegativeButton("Close", null).show();
    }

    private JSONObject playerPlaylist(MediaItem song) {
        try {
            return PlaylistPlaybackSource.editableSource(this, song);
        } catch (Exception unavailable) {
            // A detached playlist must not block the ordinary Player controls.
            return null;
        }
    }

    private void confirmPlaylistDislike(MediaItem song, JSONObject source) {
        String title = PlaylistContentsData.title(Objects.toString(song.mediaMetadata.title, ""), "");
        new android.app.AlertDialog.Builder(this).setTitle("Dislike in this playlist?")
                .setMessage("Skip “" + title + "” and leave it out of “" + source.optString("name")
                        + "”? The song stays in your library and other playlists.")
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Dislike", (dialog, index) -> {
                    Player queue = PlaybackService.player();
                    try {
                        if (!PlaylistPlaybackSource.dislikeCurrent(this, queue, song, source)) {
                            Toast.makeText(this, "The song or playlist changed. Nothing was removed.", Toast.LENGTH_LONG).show();
                            return;
                        }
                    } catch (Exception error) {
                        Toast.makeText(this, PlainError.message(error), Toast.LENGTH_LONG).show();
                        return;
                    }
                    Toast.makeText(this, "Left out of " + source.optString("name"), Toast.LENGTH_SHORT).show();
                }).show();
    }
    private void drawPlayer(){
        boolean shortScreen=getResources().getConfiguration().screenHeightDp<520;int coverSize=shortScreen?64:112;
        if(shortScreen)page.setOrientation(LinearLayout.HORIZONTAL);
        if(!shortScreen){LinearLayout spectrum=card();spectrum.setPadding(dp(6),dp(5),dp(6),dp(5));spectrum.addView(new SpectrumView(this),new LinearLayout.LayoutParams(-1,dp(40)));}
        LinearLayout now=card();if(shortScreen){LinearLayout.LayoutParams layout=(LinearLayout.LayoutParams)now.getLayoutParams();layout.width=0;layout.height=-1;layout.weight=1;}now.setPadding(dp(5),dp(5),dp(5),dp(3));
        LinearLayout display=new LinearLayout(this);display.setPadding(dp(4),dp(4),dp(4),dp(4));display.setBackground(Chrome.panel(appearance,true));
        artwork=new ImageView(this);artwork.setImageDrawable(new CardIcon(this,"vinyl",accent));artwork.setBackground(Chrome.highlighted(appearance,accent));artwork.setClipToOutline(true);artwork.setScaleType(ImageView.ScaleType.CENTER_INSIDE);artwork.setContentDescription("Album artwork");display.addView(artwork,new LinearLayout.LayoutParams(dp(coverSize),dp(coverSize)));
        LinearLayout copy=new LinearLayout(this);copy.setOrientation(LinearLayout.VERTICAL);copy.setPadding(dp(8),0,0,0);copy.setMinimumHeight(dp(coverSize));display.addView(copy,new LinearLayout.LayoutParams(0,-2,1));
        title=label("Choose a song",20,text);title.setTypeface(null,Typeface.BOLD);title.setMaxLines(2);title.setEllipsize(android.text.TextUtils.TruncateAt.END);copy.addView(title);
        details=label("Phone audio",12,text);details.setMaxLines(2);copy.addView(details);now.addView(display);
        seek=new SeekBar(this);seek.setMax(1000);seek.setProgressTintList(android.content.res.ColorStateList.valueOf(accent));seek.setThumbTintList(android.content.res.ColorStateList.valueOf(accent));seek.setContentDescription("Playback position");now.addView(seek,new LinearLayout.LayoutParams(-1,dp(48)));
        seek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onStartTrackingTouch(SeekBar b){dragging=true;}public void onStopTrackingTouch(SeekBar b){if(player!=null&&player.getDuration()>0)player.seekTo(player.getDuration()*b.getProgress()/1000);dragging=false;}public void onProgressChanged(SeekBar b,int v,boolean u){}});
        LinearLayout times=new LinearLayout(this);clock=label("00:00",12,text);durationLabel=label("--:--",12,text);durationLabel.setGravity(android.view.Gravity.END);times.addView(clock,new LinearLayout.LayoutParams(0,-2,1));times.addView(durationLabel,new LinearLayout.LayoutParams(0,-2,1));now.addView(times);
        LinearLayout controls=new LinearLayout(this);rowButton(controls,"|◀",()->{if(player!=null)player.seekToPreviousMediaItem();});controls.getChildAt(0).setContentDescription("Previous track");
        play=button("▶",()->{if(player==null||player.getMediaItemCount()==0)return;if(player.isPlaying())player.pause();else{if(player.getPlaybackState()==Player.STATE_ENDED)player.seekToDefaultPosition();player.prepare();player.play();}refresh();});play.setContentDescription("Play or pause");play.setBackground(Chrome.button(appearance,true));play.setTextColor(Color.BLACK);controls.addView(play,new LinearLayout.LayoutParams(0,dp(50),1));
        rowButton(controls,"■",()->{if(player!=null){player.pause();player.seekToDefaultPosition();}refresh();});controls.getChildAt(2).setContentDescription("Stop playback");rowButton(controls,"▶|",()->{if(player!=null)player.seekToNextMediaItem();});controls.getChildAt(3).setContentDescription("Next track");
        for(int i=0;i<controls.getChildCount();i++)transportButtons.add(controls.getChildAt(i));
        now.addView(controls);
        LinearLayout tools=new LinearLayout(this);rowButton(tools,"EQ",this::equalizer);rowButton(tools,"Add music",this::addMusic);rowButton(tools,"Options",this::playerOptions);now.addView(tools);
        if(shortScreen){page.removeView(now);ScrollView controlsScroll=new ScrollView(this);controlsScroll.setFillViewport(false);controlsScroll.addView(now,new ScrollView.LayoutParams(-1,-2));page.addView(controlsScroll,0,new LinearLayout.LayoutParams(0,-1,1));}
        drawPlayerQueue();
    }
    private void addMusic(){MenuSheet.list(this,"Add music",new String[]{"Scan folder","Select songs"},(d,n)->{if(n==0)scanFolder();else importSongs();});}
    private void drawPlayerQueue(){
        LinearLayout queue=card();queue.setPadding(dp(4),dp(3),dp(4),dp(4));LinearLayout.LayoutParams layout=(LinearLayout.LayoutParams)queue.getLayoutParams();if(getResources().getConfiguration().screenHeightDp<520){layout.width=0;layout.height=-1;}else layout.height=0;layout.weight=1;
        TextView heading=label("Up next",14,Chrome.ink(appearance,false));heading.setTypeface(null,Typeface.BOLD);heading.setPadding(dp(5),dp(4),dp(5),dp(4));heading.setBackground(Chrome.button(appearance,false));queue.addView(heading);
        ScrollView scroll=new ScrollView(this);queueScroll=scroll;int queueOffset=scrollPositions.getOrDefault("player-queue",0);scroll.post(()->scroll.scrollTo(0,queueOffset));scroll.setBackground(Chrome.panel(appearance,true));queue.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));LinearLayout rows=new LinearLayout(this);rows.setOrientation(LinearLayout.VERTICAL);scroll.addView(rows);
        final boolean radio=isRadio();final List<MediaItem> items=new ArrayList<>();try{if(radio)items.addAll(LibraryStore.read(this));else if(player!=null)for(int i=0;i<player.getMediaItemCount();i++)items.add(player.getMediaItemAt(i));}catch(Exception error){message="Cannot read local library: "+PlainError.message(error);}
        if(items.isEmpty()){TextView empty=label("Your queue is empty · add music to get started",14,muted);empty.setPadding(dp(8),dp(10),dp(8),dp(10));rows.addView(empty);rows.addView(button("+ Add music",this::addMusic));}
        for(int i=0;i<Math.min(queueLimit,items.size());i++){final int index=i;MediaItem item=items.get(i);TextView song=label((i+1)+".  "+item.mediaMetadata.title,14,text);song.setSingleLine(true);song.setEllipsize(android.text.TextUtils.TruncateAt.END);song.setGravity(android.view.Gravity.CENTER_VERTICAL);song.setPadding(dp(8),0,dp(6),0);song.setContentDescription("Play "+item.mediaMetadata.title);song.setOnClickListener(v->{if(player==null)return;if(radio)player.setMediaItems(items);player.seekTo(index,0);player.prepare();player.play();refresh();});rows.addView(song,new LinearLayout.LayoutParams(-1,dp(48)));playerRows.add(song);}
        if(items.size()>queueLimit)rows.addView(button("Show 100 more songs",()->{queueLimit+=100;draw();}));
    }
    private static final String[] LIBRARY_TABS={"Music","Playlists","Devices","Analyze","Tools"};
    /** Library: the same five sections as the desktop, with ☰ menus instead of button rows. */
    private void drawLibrary(){
        if(libraryTab.equals("Songs"))libraryTab="Music";
        if(libraryTab.equals("Folders")){libraryTab="Music";libraryFacet="Folders";libraryValue="";}
        if(libraryTab.equals("Offline"))libraryTab="Devices";
        LinearLayout tabs=new LinearLayout(this);tabs.setTag("library-tabs");
        for(String section:LIBRARY_TABS){boolean selected=libraryTab.equals(section);Button tab=button(section,()->{libraryTab=section;draw();});tab.setSelected(selected);tab.setTextColor(selected?Chrome.ink(appearance,true):muted);tab.setBackground(Chrome.button(appearance,selected));tab.setTextSize(13);tab.setContentDescription("Library "+section+(selected?", selected":""));LinearLayout.LayoutParams slot=new LinearLayout.LayoutParams(0,dp(48),1);slot.setMargins(dp(1),0,dp(1),0);tabs.addView(tab,slot);}
        page.addView(tabs,new LinearLayout.LayoutParams(-1,-2));
        switch(libraryTab){
            case "Playlists":TextView summary=label("",13,muted);summary.setTag("library-playlists-summary");page.addView(summary);page.addView(new PhoneLibraryPanel(this,appearance,new PhoneLibraryPanel.Host(){public void summary(int playlists,int offline,boolean synced){summary.setText(playlists+" playlists · "+offline+" saved offline · Sync "+PlaylistSync.connectionLabel(MainActivity.this));}public void play(List<MediaItem> items){if(player!=null&&!items.isEmpty()){player.setMediaItems(items);player.prepare();player.play();message="Playlist playing";}}public void dj(List<MediaItem> items,org.json.JSONObject rules){DjEngine engine=PlaybackService.dj();if(engine==null){Toast.makeText(MainActivity.this,"DJ is starting. Try again in a moment.",Toast.LENGTH_SHORT).show();return;}if(!engine.startPlaylist(items,rules))Toast.makeText(MainActivity.this,engine.message,Toast.LENGTH_LONG).show();selectModule("AMP DJ");}}));break;
            case "Devices":drawLibraryDevices();break;
            case "Analyze":drawLibraryAnalyze();break;
            case "Tools":drawLibraryTools();break;
            default:drawQueue(true);
        }
    }
    private void drawLibraryDevices(){
        int songs=0,lists=0;boolean sync=false;List<File> albums=RadioOffline.albums(this);
        try{songs=LibraryStore.read(this).size();lists=PhonePlaylists.read(this).length();sync=PlaylistSync.enabled(this);}catch(Exception ignored){}
        LinearLayout phone=card();phone.addView(label("This phone",16,accent));
        phone.addView(label(songs+" songs · "+lists+" playlists · "+albums.size()+" saved offline",14,text));
        Button syncRow=button("Playlist sync · "+(sync?PlaylistSync.connectionLabel(this):"Paused"),()->PlaylistSyncUi.settings(this));syncRow.setTag("library-sync-settings");syncRow.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);phone.addView(syncRow,new LinearLayout.LayoutParams(-1,dp(48)));
        LinearLayout downloads=card();downloads.addView(label("Saved offline on this phone",16,accent));
        if(albums.isEmpty())downloads.addView(label("Open a server playlist in Playlists and pick Download offline to play it away from home.",14,muted));
        for(File folder:albums)try{String name=RadioOffline.album(folder).optString("name","Playlist");Button offlineButton=button(name,()->openDownloadedPlaylist(folder));offlineButton.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);offlineButton.setOnLongClickListener(v->{RadioOffline.reviewConflicts(this,folder);return true;});downloads.addView(offlineButton,new LinearLayout.LayoutParams(-1,dp(48)));}catch(Exception ignored){}
        LinearLayout backups=card();backups.addView(label("Backed up on the server",16,accent));
        JSONArray paired=PlaylistSyncMusic.serverDevices(this);
        long checked=PlaylistSyncMusic.serverDevicesChecked(this);
        String backupStatus=PlaylistSyncMusic.status;
        boolean connected=PlaylistSync.hasBinding(this);
        if(!connected)backups.addView(label("No server picked. Choose one in Saved servers below; each paired device's backup then shows here.",13,muted));
        else if(checked==0)backups.addView(label("Checking the server for backup counts… They appear after the first backup check, usually within a minute.",13,muted));
        else backups.addView(label("Counts from the server · checked "+android.text.format.DateUtils.getRelativeTimeSpanString(checked),13,muted));
        if(backupStatus!=null&&!backupStatus.isEmpty())backups.addView(label("This phone: "+backupStatus,13,muted));
        Button backupNow=button("Back up now",()->{PlaylistSync.wake(this);android.widget.Toast.makeText(this,"Backing up this phone's music. Counts update when the server replies.",android.widget.Toast.LENGTH_LONG).show();});
        backupNow.setTag("library-backup-now");backups.addView(backupNow,new LinearLayout.LayoutParams(-1,dp(48)));
        for(int i=0;i<paired.length();i++){JSONObject d=paired.optJSONObject(i);if(d==null)continue;
            int backed=d.optInt("backed_up"),lists2=d.optInt("playlists"),waiting=d.optInt("waiting");
            String line=!d.optBoolean("shared",true)?"Hasn't shared its music yet · "+lists2+(lists2==1?" playlist":" playlists")
                :d.optInt("own_songs")==0?"No music on this device · "+lists2+(lists2==1?" playlist":" playlists")
                :backed+" backed up · "+lists2+(lists2==1?" playlist":" playlists")+(waiting>0?" · "+waiting+" waiting":"");
            Button chip=button(d.optString("name","Device")+"\n"+line,()->new android.app.AlertDialog.Builder(this).setTitle(d.optString("name","Device")).setMessage(backed+" songs from this device are stored on the server.\n"+waiting+" songs are still only on the device; they copy over with Music backup on that device.\n"+lists2+(lists2==1?" playlist":" playlists")+" saved on the server.").setPositiveButton("Close",null).show());
            chip.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);chip.setMaxLines(2);chip.setTag("library-device-"+d.optString("device_id"));backups.addView(chip,new LinearLayout.LayoutParams(-1,-2));}
        LinearLayout servers=card();servers.addView(label("Servers and other devices",16,accent));
        servers.addView(label("Songs on your PC, server and TV play here over your home network. Pick a server to use its playlists.",13,muted));
        Button choose=button("Saved servers…",()->PlaylistSyncUi.settings(this));choose.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);servers.addView(choose,new LinearLayout.LayoutParams(-1,dp(48)));
    }
    private void drawLibraryAnalyze(){
        List<MediaItem> all=new ArrayList<>();try{all.addAll(LibraryStore.read(this));}catch(Exception error){message="Cannot read local library: "+PlainError.message(error);}
        List<MediaItem> waiting=new ArrayList<>();for(MediaItem item:all)if(!(PhonePlaylists.bpm(this,item)>0))waiting.add(item);
        LinearLayout summary=card();summary.addView(label("Analyze",16,accent));
        summary.addView(label((all.size()-waiting.size())+" of "+all.size()+" songs have a tempo",14,text));
        summary.addView(label("Full analysis (cues, sections, energy curve) runs on your PC or server and syncs here. On the phone you can set tempo, key and energy by hand.",13,muted));
        LinearLayout rows=card();rows.addView(label(waiting.isEmpty()?"Nothing waiting":"Waiting for tempo",15,accent));
        int shown=0;for(MediaItem item:waiting){if(shown++>=queueLimit){rows.addView(button("Show 100 more songs",()->{queueLimit+=100;draw();}));break;}Button edit=button(item.mediaMetadata.title+"\nSet tempo, key and energy",()->PhoneLibraryPanel.trackDetails(this,item));edit.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);edit.setMaxLines(2);edit.setTag("library-analyze-"+item.mediaId);rows.addView(edit,new LinearLayout.LayoutParams(-1,-2));}
    }
    private void drawLibraryTools(){
        LinearLayout tools=card();tools.addView(label("Tools",16,accent));
        String[][] rows={{"Add a music folder","Scan a folder and its subfolders"},{"Select songs","Pick individual files"},{"Browse folders","Songs by folder"},{"Mark content…","Clean, explicit, AI, clips"},{"Equalizer","Phone playback sound"},{"Playlist sync","Server, sharing and offline"}};
        for(int i=0;i<rows.length;i++){final int n=i;Button tool=button(rows[i][0]+"\n"+rows[i][1],()->{switch(n){case 0:scanFolder();break;case 1:importSongs();break;case 2:libraryTab="Music";libraryFacet="Folders";libraryValue="";draw();break;case 3:try{markLibraryContents(LibraryStore.read(this));}catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}break;case 4:equalizer();break;default:PlaylistSyncUi.settings(this);}});tool.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);tool.setMaxLines(2);tool.setTag("library-tool-"+i);tools.addView(tool,new LinearLayout.LayoutParams(-1,-2));}
    }
    private void openDownloadedPlaylist(File folder){try{
        JSONObject album=RadioOffline.album(folder),selected=PlaylistPlaybackSource.offlineList(this,folder);
        if(selected!=null){PlaylistContentsUi.show(this,appearance,selected,new PlaylistContentsUi.Actions(){
            public void play(JSONObject list,boolean dj){try{playDownloadedPlaylist(LibraryOffline.items(MainActivity.this,list),list,dj);}catch(Exception error){Toast.makeText(MainActivity.this,PlainError.message(error),Toast.LENGTH_LONG).show();}}
            public void edit(JSONObject list){PlaylistSyncUi.edit(MainActivity.this,list,()->{try{playDownloadedPlaylist(LibraryOffline.items(MainActivity.this,list),list,false);}catch(Exception error){Toast.makeText(MainActivity.this,PlainError.message(error),Toast.LENGTH_LONG).show();}});}
            public void manage(JSONObject list){MenuSheet.list(MainActivity.this,"Downloaded playlist",new String[]{"Update downloaded songs","Review sync changes","Remove download from phone"},(dialog,choice)->{try{if(choice==0)LibraryOffline.start(MainActivity.this,list);else if(choice==1)RadioOffline.reviewConflicts(MainActivity.this,folder);else LibraryOffline.confirmRemoval(MainActivity.this,list,MainActivity.this::draw);}catch(Exception error){Toast.makeText(MainActivity.this,PlainError.message(error),Toast.LENGTH_LONG).show();}});}
        });return;}
        // Older station downloads have no editable synchronized playlist. Keep browsing and explicit playback.
        JSONArray entries=album.getJSONArray("items");String[] titles=new String[entries.length()];for(int index=0;index<entries.length();index++){JSONObject item=entries.getJSONObject(index);titles[index]=PlaylistContentsData.title(item.optString("title"),item.optString("file"))+" · Downloaded";}
        new android.app.AlertDialog.Builder(this).setTitle(album.optString("name","Downloaded playlist")).setMessage("This older download has no linked playlist to edit. Songs remain playable.").setItems(titles,null)
            .setPositiveButton("Play",(d,n)->{try{playDownloadedPlaylist(RadioOffline.items(folder),new JSONObject(),false);}catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}})
            .setNeutralButton("Play in DJ",(d,n)->{try{playDownloadedPlaylist(RadioOffline.items(folder),new JSONObject(),true);}catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}}).setNegativeButton("Close",null).show();
    }catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}}
    private void playDownloadedPlaylist(List<MediaItem> items,JSONObject list,boolean dj)throws Exception {
        LibraryOffline.requireCurrent(this,items);if(items.isEmpty())throw new IllegalStateException("No downloaded songs are included in this playlist");
        if(dj){DjEngine engine=PlaybackService.dj();if(engine==null)throw new IllegalStateException("DJ is starting; try again in a moment");if(!engine.startPlaylist(items,list))throw new IllegalStateException(engine.message);selectModule("AMP DJ");}
        else{if(player==null)throw new IllegalStateException("Player is starting; try again in a moment");player.setMediaItems(PlaylistPlaybackSource.bind(this,items,list));player.prepare();player.play();message="Downloaded playlist playing";}
    }
    private void drawQueue(boolean editable){
        LinearLayout queue=card();
        if(editable){LinearLayout head=new LinearLayout(this);head.setGravity(android.view.Gravity.CENTER_VERTICAL);head.addView(label("Music",18,text),new LinearLayout.LayoutParams(0,-2,1));Button add=button(importing?"…":"☰",this::libraryAddMenu);add.setTag("library-add-music");add.setContentDescription("Add music; import songs or folders");add.setEnabled(!importing);add.setTextSize(20);head.addView(add,new LinearLayout.LayoutParams(dp(52),dp(48)));queue.addView(head);}
        else queue.addView(label("Now Playing",16,accent));
        final boolean radio=isRadio();final List<MediaItem> localItems=new ArrayList<>();
        try{if(radio||editable)localItems.addAll(LibraryStore.read(this));else if(player!=null)for(int i=0;i<player.getMediaItemCount();i++)localItems.add(player.getMediaItemAt(i));}catch(Exception error){message="Cannot read local library: "+PlainError.message(error);}
        if(editable){android.widget.HorizontalScrollView chipScroll=new android.widget.HorizontalScrollView(this);chipScroll.setHorizontalScrollBarEnabled(false);LinearLayout browse=new LinearLayout(this);chipScroll.addView(browse);for(String facet:new String[]{"All songs","Artists","Albums","Folders"}){boolean on=facet.equals("All songs")?libraryFacet.isEmpty():libraryFacet.equals(facet);Button chip=button(facet,()->{if(facet.equals("All songs")){libraryFacet="";libraryValue="";draw();return;}if(facet.equals("Folders")){libraryFacet="Folders";libraryValue="";libraryFolder="";draw();return;}java.util.SortedSet<String> values=new java.util.TreeSet<>(String.CASE_INSENSITIVE_ORDER);for(MediaItem item:localItems){CharSequence v=facet.equals("Artists")?item.mediaMetadata.artist:item.mediaMetadata.albumTitle;values.add(v==null||v.toString().trim().isEmpty()?"Unknown":v.toString());}String[] names=values.toArray(new String[0]);MenuSheet.list(this,facet,names,(d,n)->{libraryFacet=facet;libraryValue=names[n];draw();});});chip.setSelected(on);chip.setTextColor(on?0xff0b0e13:text);android.graphics.drawable.GradientDrawable pill=new android.graphics.drawable.GradientDrawable();pill.setCornerRadius(dp(18));pill.setColor(on?0xfff2f4f7:0);pill.setStroke(dp(1),on?0xfff2f4f7:0xff2a3240);chip.setBackground(pill);chip.setPadding(dp(14),0,dp(14),0);LinearLayout.LayoutParams slot=new LinearLayout.LayoutParams(-2,dp(40));slot.setMargins(0,dp(4),dp(6),dp(4));browse.addView(chip,slot);}queue.addView(chipScroll);if(!libraryFacet.isEmpty()&&!libraryFacet.equals("Folders"))queue.addView(label(libraryFacet+" · "+libraryValue,14,accent));}
        if(editable&&libraryFacet.equals("Folders"))drawFolderNavigation(queue,localItems);
        EditText search=new EditText(this);search.setSingleLine(true);search.setHint("Search your songs");search.setTextColor(text);search.setHintTextColor(muted);search.setContentDescription("Search phone music");search.setMinHeight(dp(48));search.setText(musicQuery);queue.addView(search);
        LinearLayout rows=new LinearLayout(this);rows.setOrientation(LinearLayout.VERTICAL);queue.addView(rows);
        Runnable filter=()->{rows.removeAllViews();drawMusicRows(rows,localItems,radio,editable,search.getText().toString().trim().toLowerCase(Locale.ROOT));};
        search.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence t,int a,int c,int d){}public void onTextChanged(CharSequence t,int a,int b,int c){musicQuery=t.toString();filter.run();}public void afterTextChanged(android.text.Editable t){}});filter.run();
    }
    private void drawMusicRows(LinearLayout rows,List<MediaItem> localItems,boolean radio,boolean editable,String query){
        int matches=0,shown=0;final List<MediaItem> playbackItems=editable?new ArrayList<>():localItems;
        for(int i=0;i<localItems.size();i++){
            MediaItem candidate=localItems.get(i);
            if(editable&&libraryFacet.equals("Folders")&&!PhoneLibraryFolders.inside(PhoneLibraryFolders.of(this,candidate),libraryFolder))continue;
            if(editable&&!libraryFacet.isEmpty()&&!libraryFacet.equals("Folders")){CharSequence value=libraryFacet.equals("Artists")?candidate.mediaMetadata.artist:candidate.mediaMetadata.albumTitle;String group=value==null||value.toString().trim().isEmpty()?"Unknown":value.toString();if(!group.equalsIgnoreCase(libraryValue))continue;}
            String description=String.valueOf(candidate.mediaMetadata.title)+" "+String.valueOf(candidate.mediaMetadata.artist)+" "+String.valueOf(candidate.mediaMetadata.albumTitle);
            if(!description.toLowerCase(Locale.ROOT).contains(query))continue;if(editable)playbackItems.add(candidate);matches++;if(shown++>=queueLimit)continue;
            final int index=editable?matches-1:i;MediaItem item=candidate;LinearLayout row=new LinearLayout(this);row.setGravity(android.view.Gravity.CENTER_VERTICAL);row.setPadding(dp(4),dp(5),dp(4),dp(5));row.setBackground(Chrome.panel(appearance,false));
            ImageView cover=new ImageView(this);Chrome.artwork(cover,item,accent);cover.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);LinearLayout.LayoutParams art=new LinearLayout.LayoutParams(dp(48),dp(48));art.setMargins(0,0,dp(6),0);row.addView(cover,art);
            String artist=item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString();
            double tempo=PhonePlaylists.bpm(this,item);String key=getSharedPreferences("phone-track-details",0).getString(item.mediaId+":key","");
            StringBuilder meta=new StringBuilder(artist);if(tempo>0)meta.append(meta.length()>0?" · ":"").append(Math.round(tempo));if(!key.isEmpty())meta.append(meta.length()>0?" · ":"").append(key);
            Button song=button(item.mediaMetadata.title+(meta.length()==0?"":"\n"+meta),()->playLibrarySong(playbackItems,index,radio||editable));song.setTag("library-play-"+item.mediaId);song.setContentDescription("Play "+item.mediaMetadata.title);row.setOnClickListener(v->playLibrarySong(playbackItems,index,radio||editable));cover.setOnClickListener(v->row.performClick());song.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);song.setOnLongClickListener(v->{PhoneLibraryPanel.trackDetails(this,item);return true;});song.setTextSize(14);song.setMaxLines(2);song.setEllipsize(android.text.TextUtils.TruncateAt.END);row.addView(song,new LinearLayout.LayoutParams(0,-2,1));
            if(editable){TextView status=label(tempo>0?"Analysed":"Waiting",11,tempo>0?0xff86efac:0xfffcd34d);status.setPadding(dp(4),0,dp(4),0);row.addView(status);Button menu=button("☰",()->librarySongMenu(item,playbackItems,index));menu.setTextSize(18);menu.setContentDescription("Song options for "+item.mediaMetadata.title);menu.setTag("library-song-menu-"+item.mediaId);row.addView(menu,new LinearLayout.LayoutParams(dp(48),dp(50)));}LinearLayout.LayoutParams songCard=new LinearLayout.LayoutParams(-1,-2);songCard.setMargins(0,dp(5),0,0);rows.addView(row,songCard);
        }
        if(editable&&!playbackItems.isEmpty()){Button mark=button("Mark content · "+playbackItems.size()+" matching songs…",()->markLibraryContents(playbackItems));mark.setTag("library-mark-content");rows.addView(mark,0,new LinearLayout.LayoutParams(-1,dp(48)));}
        if(matches>queueLimit)rows.addView(button("Show 100 more songs",()->{queueLimit+=100;draw();}));
        if(matches==0)rows.addView(label(localItems.isEmpty()?"No songs yet. Scan a music folder to begin.":"No songs match your search.",14,muted));
    }
    private void playLibrarySong(List<MediaItem> items,int index,boolean replaceQueue){
        if(player==null){message="Player is starting. Try Play again in a moment.";Toast.makeText(this,message,Toast.LENGTH_SHORT).show();return;}
        try{LibraryOffline.requireCurrent(this,items);PlaybackService.switchToPlayer();if(replaceQueue)player.setMediaItems(items);player.seekTo(index,0);player.prepare();player.play();message="Playing "+items.get(index).mediaMetadata.title;refresh();}
        catch(Exception error){message="Could not play this song: "+PlainError.message(error);Toast.makeText(this,message,Toast.LENGTH_LONG).show();refresh();}
    }
    private void libraryAddMenu(){
        List<MenuSheet.Item> items=new ArrayList<>();
        items.add(new MenuSheet.Item("Add a music folder").hint("Includes subfolders"));
        items.add(new MenuSheet.Item("Select songs"));
        items.add(new MenuSheet.Item("Browse folders").divider());
        items.add(new MenuSheet.Item("Mark content of these songs…"));
        MenuSheet.show(this,"Add music","To the Library on this phone",accent,items,(d,n)->{
            if(n==0)scanFolder();else if(n==1)importSongs();else if(n==2){libraryFacet="Folders";libraryValue="";libraryFolder="";draw();}
            else try{markLibraryContents(LibraryStore.read(this));}catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}
        });
    }
    private void librarySongMenu(MediaItem item,List<MediaItem> items,int index){
        boolean ready=player!=null;
        List<MenuSheet.Item> rows=new ArrayList<>();
        rows.add(new MenuSheet.Item("Play now"));
        rows.add(new MenuSheet.Item("Play next").enabled(ready,"Player is starting"));
        rows.add(new MenuSheet.Item("Add to queue").enabled(ready,"Player is starting"));
        rows.add(new MenuSheet.Item("Send to Auto Mix").hint("Starts Auto Mix with this song"));
        rows.add(new MenuSheet.Item("Add to playlist…").divider());
        rows.add(new MenuSheet.Item("Tempo, key and energy…"));
        rows.add(new MenuSheet.Item("Mark content…"));
        rows.add(new MenuSheet.Item("Remove from library…").divider().danger());
        String artist=item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString();
        MenuSheet.show(this,String.valueOf(item.mediaMetadata.title),artist,accent,rows,(dialog,choice)->{
            if(choice==0)playLibrarySong(items,index,true);
            if(choice==1){player.addMediaItem(Math.min(player.getMediaItemCount(),player.getCurrentMediaItemIndex()+1),item);Toast.makeText(this,"Plays next",Toast.LENGTH_SHORT).show();}
            if(choice==2){player.addMediaItem(item);Toast.makeText(this,"Added to queue",Toast.LENGTH_SHORT).show();}
            if(choice==3){DjEngine engine=PlaybackService.dj();if(engine==null){Toast.makeText(this,"DJ is starting. Try again in a moment.",Toast.LENGTH_SHORT).show();return;}if(!engine.startPlaylist(Collections.singletonList(item),null))Toast.makeText(this,engine.message,Toast.LENGTH_LONG).show();else selectModule("AMP DJ");}
            if(choice==4)addSongToPlaylist(item);
            if(choice==5)PhoneLibraryPanel.trackDetails(this,item);
            if(choice==6)markLibraryContent(item);
            if(choice==7)new android.app.AlertDialog.Builder(this).setTitle("Remove from Library?").setMessage("This removes only the Library entry. The audio file, playlists and current playback queue stay in place.").setNegativeButton("Keep song",null).setPositiveButton("Remove entry",(d,n)->{try{LibraryStore.Snapshot snapshot=LibraryStore.snapshot(this);List<MediaItem> saved=snapshot.items;saved.removeIf(song->song.mediaId.equals(item.mediaId)&&java.util.Objects.equals(song.localConfiguration,item.localConfiguration));LibraryStore.write(this,snapshot,saved);message="Library entry removed. Use Add music to add the file again.";draw();}catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}}).show();
        });
    }
    /** Adds a song to one of the phone's own (non-smart) playlists. Server playlists change in their editor. */
    private void addSongToPlaylist(MediaItem item){
        try{
            org.json.JSONArray all=PhonePlaylists.local(this);List<org.json.JSONObject> lists=new ArrayList<>();List<String> names=new ArrayList<>();
            for(int i=0;i<all.length();i++){org.json.JSONObject list=all.getJSONObject(i);if(!list.optBoolean("smart")){lists.add(list);names.add(list.optString("name","Playlist"));}}
            if(lists.isEmpty()){Toast.makeText(this,"Make a playlist in Library › Playlists first.",Toast.LENGTH_LONG).show();return;}
            MenuSheet.list(this,"Add to playlist",names.toArray(new String[0]),(d,n)->{try{org.json.JSONObject list=lists.get(n);org.json.JSONArray songs=list.optJSONArray("songs");if(songs==null){songs=new org.json.JSONArray();list.put("songs",songs);}for(int i=0;i<songs.length();i++)if(item.mediaId.equals(songs.optString(i))){Toast.makeText(this,"Already in "+names.get(n),Toast.LENGTH_SHORT).show();return;}songs.put(item.mediaId);PhonePlaylists.save(this,list);Toast.makeText(this,"Added to "+names.get(n),Toast.LENGTH_SHORT).show();}catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}});
        }catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}
    }
    private void markLibraryContents(List<MediaItem> items){
        if(contentReview!=null&&contentReview.busy()){Toast.makeText(this,"Content markings are still saving.",Toast.LENGTH_LONG).show();return;}
        if(contentReview!=null)contentReview.close();
        contentReview=new PhoneContentReview(this,items,this::draw);
        contentReview.show();
    }
    private void markLibraryContent(MediaItem item){
        try{
            ContentReviewProtocol.Review review=ContentReviewProtocol.capture(getApplicationContext(),item);
            String[] labels={"Clean","Explicit","Unknown"};
            MenuSheet.list(this,"Mark "+item.mediaMetadata.title,labels,(dialog,which)->{
                try{
                    ContentReviewProtocol.submit(()->{
                        try{ContentReviewProtocol.SavedReview saved=review.save(labels[which]);handler.post(()->{
                            DjEngine dj=PlaybackService.existingDj();if(dj!=null)dj.applyContent(saved);
                            if(isFinishing()||isDestroyed())return;message="Marked "+saved.label+" "+saved.destination()+".";draw();Toast.makeText(this,message,Toast.LENGTH_SHORT).show();
                        });}catch(Exception error){handler.post(()->{if(!isFinishing()&&!isDestroyed())Toast.makeText(this,"Content marking not confirmed: "+PlainError.message(error),Toast.LENGTH_LONG).show();});}
                    });
                    Toast.makeText(this,"Saving content marking…",Toast.LENGTH_SHORT).show();
                }catch(java.util.concurrent.RejectedExecutionException busy){Toast.makeText(this,"Another marking is still saving. Try again when it finishes.",Toast.LENGTH_LONG).show();}
            });
        }catch(Exception error){Toast.makeText(this,PlainError.message(error),Toast.LENGTH_LONG).show();}
    }
    private void drawFolderNavigation(LinearLayout parent,List<MediaItem> items){
        Set<String> paths=new HashSet<>();for(MediaItem item:items)paths.add(PhoneLibraryFolders.of(this,item));
        parent.addView(label(libraryFolder.isEmpty()?"Folders · all phone music":libraryFolder,16,accent));
        if(!libraryFolder.isEmpty()){LinearLayout actions=new LinearLayout(this);actions.addView(button("‹ Parent folder",()->{libraryFolder=PhoneLibraryFolders.parent(libraryFolder);draw();}),new LinearLayout.LayoutParams(0,dp(48),1));actions.addView(button("All folders",()->{libraryFolder="";draw();}),new LinearLayout.LayoutParams(0,dp(48),1));parent.addView(actions);}
        for(String folder:PhoneLibraryFolders.children(paths,libraryFolder)){Button open=button("▸  "+PhoneLibraryFolders.label(folder),()->{libraryFolder=folder;libraryFacet="";libraryValue="";queueLimit=100;draw();});open.setTag("library-folder-"+folder);open.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);parent.addView(open,new LinearLayout.LayoutParams(-1,dp(48)));}
        parent.addView(label("Songs in this folder and its subfolders",13,muted));
    }
    private void refresh() {
        if(playbackContext!=null){String context=module.equals("AMP Library")?"Library · music, playlists & offline files":module.equals("AMP DJ")?"DJ · two-deck mixing · Android playback":module.equals("AMP Remote")?"REMOTE · controls your selected computer":module.equals("AMP Cast")?"Cast · stream playlists and choose speakers":PlaybackService.owner().equals("dj")?"PHONE · DJ playback · Android audio output":"PHONE · Player · Android audio output";if(!context.contentEquals(playbackContext.getText()))playbackContext.setText(context);}
        if (status == null) return; status.setText(message);status.setVisibility(message.isEmpty()||(module.equals("AMP Player")&&!importing&&!message.startsWith("Cannot")&&!message.startsWith("Could not"))?View.GONE:View.VISIBLE);
        if (player == null || title == null || clock == null || seek == null || play == null) return;
        MediaItem item = player.getCurrentMediaItem(); title.setText(item == null ? "Choose a song" : item.mediaMetadata.title);
        long duration = player.getDuration(), position = player.getCurrentPosition();
        clock.setText(time(position));durationLabel.setText(duration <= 0 ? "--:--" : time(duration));
        androidx.media3.common.MediaMetadata metadata=player.getMediaMetadata();
        String artist=metadata.artist==null?"Phone audio":metadata.artist.toString();String album=metadata.albumTitle==null?"":metadata.albumTitle.toString();
        details.setText(item==null?"Add music or choose a playlist":artist+(album.isEmpty()?"":"\n"+album)+"\n"+playbackSource(item));
        String key=item==null?"":item.mediaId; if(!key.equals(artworkKey)){artworkKey=key;displayedArtwork=null;Chrome.artwork(artwork,item,accent);}
        if(metadata.artworkData!=null&&!Arrays.equals(displayedArtwork,metadata.artworkData)){displayedArtwork=metadata.artworkData;Chrome.artworkBytes(artwork,metadata.artworkData,accent);}
        for(int i=0;i<playerRows.size();i++){boolean selected=!isRadio()&&i==player.getCurrentMediaItemIndex();TextView row=playerRows.get(i);row.setBackgroundColor(selected?accent:Color.TRANSPARENT);row.setTextColor(selected?Color.BLACK:text);row.setSelected(selected);}
        if (!dragging) seek.setProgress(duration > 0 ? (int)(position * 1000 / duration) : 0);
        for(View transport:transportButtons){boolean ready=player.getMediaItemCount()>0;transport.setEnabled(ready);transport.setAlpha(ready?1f:.4f);}
        seek.setEnabled(duration>0&&!isRadio());
        play.setText(player.isPlaying() ? "Ⅱ" : "▶");
        play.setBackground(Chrome.button(appearance,true));play.setTextColor(Chrome.ink(appearance,true));
        if(shuffleButton!=null){shuffleButton.setSelected(player.getShuffleModeEnabled());shuffleButton.setBackground(Chrome.button(appearance,player.getShuffleModeEnabled()));}
        if(repeatButton!=null){boolean repeat=player.getRepeatMode()==Player.REPEAT_MODE_ALL;repeatButton.setSelected(repeat);repeatButton.setBackground(Chrome.button(appearance,repeat));}
    }
    static String time(long millis) { return String.format(Locale.ROOT, "%02d:%02d", Math.max(0,millis)/60000, Math.max(0,millis)/1000%60); }
    private void syncSavedLibrary() {
        if(isRadio() || (player!=null&&player.getMediaItemCount()>0))return;
        try {
            List<MediaItem> saved = LibraryStore.read(this);
            boolean same = saved.size() == player.getMediaItemCount();
            if (same) for (int i=0; i<saved.size(); i++) if (!saved.get(i).mediaId.equals(player.getMediaItemAt(i).mediaId)) { same=false; break; }
            if (same) return;
            String current = player.getCurrentMediaItem() == null ? "" : player.getCurrentMediaItem().mediaId;
            int index=0; for (int i=0;i<saved.size();i++) if (saved.get(i).mediaId.equals(current)) index=i;
            long position=player.getCurrentPosition(); boolean playing=player.getPlayWhenReady();
            player.setMediaItems(saved, index, position);
            if (playing && !saved.isEmpty()) { player.prepare(); player.play(); }
        } catch (Exception error) { message = "Cannot load saved library: " + PlainError.message(error); }
    }
    static String playbackSource(MediaItem item) {
        if (item.mediaId.equals("amp-radio")) return "Network stream";
        if (PrivateLibraryPlayback.owns(item)) return "Streaming from server";
        if (item.localConfiguration != null) {
            android.net.Uri uri = item.localConfiguration.uri;
            if ("https".equalsIgnoreCase(uri.getScheme()) || "http".equalsIgnoreCase(uri.getScheme())) return "Network stream";
            if ("file".equals(uri.getScheme()) && uri.getPathSegments().contains("radio-offline")) return "Downloaded on this phone";
        }
        return "Saved on this phone";
    }

    private boolean isRadio(){return player!=null&&player.getCurrentMediaItem()!=null&&player.getCurrentMediaItem().mediaId.equals("amp-radio");}
    private void equalizer(){
        ScrollView scroll=new ScrollView(this);LinearLayout content=new LinearLayout(this);content.setPadding(dp(18),dp(8),dp(18),dp(8));content.setOrientation(LinearLayout.VERTICAL);scroll.addView(content);
        CheckBox enabled=new CheckBox(this);enabled.setText("Equalizer enabled");enabled.setChecked(prefs.getBoolean("eq-enabled",false));enabled.setOnCheckedChangeListener((v,value)->prefs.edit().putBoolean("eq-enabled",value).apply());content.addView(enabled);
        for(int i=0;i<AudioDsp.FREQUENCIES.length;i++){final int band=i;TextView name=new TextView(this);name.setText(AudioDsp.FREQUENCIES[i]+" Hz  /  "+prefs.getInt("eq-band-"+i,0)+" dB");content.addView(name);SeekBar gain=new SeekBar(this);gain.setMax(24);gain.setProgress(prefs.getInt("eq-band-"+i,0)+12);gain.setContentDescription(AudioDsp.FREQUENCIES[i]+" Hz gain");gain.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onProgressChanged(SeekBar b,int value,boolean user){if(user){prefs.edit().putInt("eq-band-"+band,value-12).apply();name.setText(AudioDsp.FREQUENCIES[band]+" Hz  /  "+(value-12)+" dB");}}public void onStartTrackingTouch(SeekBar b){}public void onStopTrackingTouch(SeekBar b){}});content.addView(gain);}
        new android.app.AlertDialog.Builder(this).setTitle("AMP Equalizer · 5 bands").setView(scroll).setNegativeButton("Flat / reset",(d,w)->{android.content.SharedPreferences.Editor edit=prefs.edit();for(int i=0;i<5;i++)edit.putInt("eq-band-"+i,0);edit.apply();}).setPositiveButton("Done",null).show();
    }
    /** Open-with is playback, not a library import or a persistent copy. */
    private void playExternalAudio() {
        if(player==null||pendingExternalAudio==null||openingExternalAudio)return;
        Intent request=pendingExternalAudio;
        openingExternalAudio=true;
        java.util.concurrent.ExecutorService worker=Executors.newSingleThreadExecutor();
        worker.execute(()->{
            MediaItem item=null;String problem="";
            try{item=ExternalAudio.prepare(this,request);}catch(Exception error){problem="Cannot open this audio file. Choose it again from Files or import it in Library.";}
            final MediaItem ready=item;final String failure=problem;
            runOnUiThread(()->{
                openingExternalAudio=false;
                if(isFinishing()||isDestroyed())return;
                if(pendingExternalAudio!=request){playExternalAudio();return;}
                if(player==null)return; // Reconnect before consuming the pending request.
                pendingExternalAudio=null;
                if(ready==null){message=failure;draw();return;}
                try{
                    // Extend a temporary content grant to the playback service, so closing
                    // the activity does not revoke access while background audio is playing.
                    if("content".equals(request.getData().getScheme())){
                        Intent grant=new Intent(this,PlaybackService.class).setAction(ExternalAudio.GRANT_ACTION)
                            .setData(request.getData()).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                        grant.setClipData(android.content.ClipData.newRawUri("Audio",request.getData()));
                        startService(grant);
                    }
                    PlaybackService.switchToPlayer();
                    player.setMediaItem(ready);player.prepare();player.play();
                    module="AMP Player";library=false;message="Opened audio file. Your saved library is unchanged.";draw();
                }catch(RuntimeException error){message="Cannot open this audio file. Choose it again from Files.";draw();}
            });
            worker.shutdown();
        });
    }
    private void importSongs() {
        if (importing) return;
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("audio/*").addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        startActivityForResult(intent, 1);
    }
    private void scanFolder() {
        if(importing)return;
        Intent intent=new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        startActivityForResult(intent,3);
    }
    @Override public void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if(request==70){if(result==RESULT_OK&&data!=null&&data.getData()!=null)importEffect(data.getData(),effectSide,effectPad);return;}
        if ((request != 1 && request != 3) || result != RESULT_OK || data == null) return;
        final Uri tree = request == 3 ? data.getData() : null;
        if(request==3 && tree==null)return;
        if(tree!=null)try{getContentResolver().takePersistableUriPermission(tree,Intent.FLAG_GRANT_READ_URI_PERMISSION);}catch(SecurityException ignored){}
        List<Uri> uris = new ArrayList<>();
        if (data.getClipData() != null) for (int i=0;i<data.getClipData().getItemCount();i++) uris.add(data.getClipData().getItemAt(i).getUri());
        else if (data.getData() != null) uris.add(data.getData());
        importing = true; message = tree==null?"Copying audio for offline playback…":"Scanning folder and subfolders…"; refresh();
        java.util.concurrent.ExecutorService worker = Executors.newSingleThreadExecutor();
        worker.execute(() -> {
            List<MediaItem> added = new ArrayList<>(); String error = "";
            Map<String,String> importedSources=new HashMap<>(),importedFolders=new HashMap<>();int skipped=0;
            Set<String> savedIds=new HashSet<>();
            try{for(MediaItem saved:LibraryStore.read(this))savedIds.add(saved.mediaId);}catch(Exception failure){error=PlainError.message(failure);}
            if(tree!=null){
                try{uris.clear();uris.addAll(FolderScanner.scan(getContentResolver(),tree));}catch(Exception failure){error="Could not scan folder: "+PlainError.message(failure);uris.clear();}
                if(!uris.isEmpty())try{FolderScanner.catalog(this,tree);}catch(Exception failure){error="Songs added without saved preparation: "+PlainError.message(failure);}
            }
            final android.content.SharedPreferences sources=getSharedPreferences("import-sources",MODE_PRIVATE);
            for (Uri uri : uris) {
                if(savedIds.contains(sources.getString(uri.toString(),""))){if(tree!=null)getSharedPreferences("phone-folders",0).edit().putString(sources.getString(uri.toString(),""),FolderScanner.folder(tree,uri)).apply();skipped++;continue;}
                File target = null;
                try {
                    String name = "Imported audio";
                    try (Cursor cursor = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) { if (cursor != null && cursor.moveToFirst()) name = cursor.getString(0); }
                    if(tree==null)getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    String prep=null;if(tree!=null)try{prep=FolderScanner.preparation(getContentResolver(),tree,uri);}catch(Exception failure){error="Some saved preparation could not be read; original songs remain playable.";}
                    MediaItem item=LibraryStore.reference(this,uri,name,prep);
                    added.add(item);
                    importedSources.put(uri.toString(),item.mediaId);if(tree!=null)importedFolders.put(item.mediaId,FolderScanner.folder(tree,uri));
                    final int count=added.size();runOnUiThread(()->{message="Indexing songs… "+count;refresh();});
                } catch (Exception failure) { error = PlainError.message(failure); }
            }
            String failure = error; final int skippedCount=skipped;
            runOnUiThread(() -> {
                importing = false;
                // Persist from the current saved library if the activity controller was stopped by the picker.
                try {
                    LibraryStore.Snapshot snapshot=LibraryStore.snapshot(this);List<MediaItem> items=snapshot.items;items.addAll(added);LibraryStore.write(this,snapshot,items);
                    if(tree!=null){String folder=android.provider.DocumentsContract.getTreeDocumentId(tree);android.content.SharedPreferences.Editor folders=getSharedPreferences("phone-folders",0).edit();for(MediaItem item:added)folders.putString(item.mediaId,importedFolders.getOrDefault(item.mediaId,folder));folders.apply();}
                    android.content.SharedPreferences.Editor sourceEditor=sources.edit();for(Map.Entry<String,String> entry:importedSources.entrySet())sourceEditor.putString(entry.getKey(),entry.getValue());sourceEditor.apply();
                    if (player != null && !isRadio()) player.addMediaItems(added);
                    message = "Added " + added.size() + " songs. Original files stay in place." + (skippedCount>0?" Skipped "+skippedCount+" already imported.":"") + (failure.isEmpty() ? "" : " "+failure);
                } catch (Exception saveError) { message = "Could not save imports: " + PlainError.message(saveError); }
                module="AMP Library";library = true; draw();
            }); worker.shutdown();
        });
    }
    private void importEffect(Uri uri,int side,int pad){
        java.util.concurrent.ExecutorService worker=Executors.newSingleThreadExecutor();
        worker.execute(()->{File target=null;String error="",name="Effect";
            try{try(Cursor cursor=getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){if(cursor!=null&&cursor.moveToFirst())name=cursor.getString(0);}
                File folder=new File(getFilesDir(),"dj-effects");if(!folder.isDirectory()&&!folder.mkdirs())throw new IOException("Cannot create effects folder");
                target=new File(folder,UUID.randomUUID()+".audio");
                try(InputStream input=getContentResolver().openInputStream(uri);OutputStream output=new FileOutputStream(target)){if(input==null)throw new IOException("Cannot read effect");byte[] bytes=new byte[32768];int size,total=0;while((size=input.read(bytes))!=-1){total+=size;if(total>8*1024*1024)throw new IOException("Use a short sound effect under 8 MB");output.write(bytes,0,size);}}
                android.media.MediaMetadataRetriever metadata=new android.media.MediaMetadataRetriever();try{metadata.setDataSource(target.getAbsolutePath());String duration=metadata.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION);if(duration!=null&&Long.parseLong(duration)>5000)throw new IOException("Sampler effects must be 5 seconds or shorter. Use AMP Lab to trim this sound.");}finally{metadata.release();}
            }catch(Exception failure){error=PlainError.message(failure);if(target!=null)target.delete();target=null;}
            final File file=target;final String problem=error,title=name;
            runOnUiThread(()->{DjEngine engine=PlaybackService.dj();if(file!=null&&engine!=null){engine.assign(side,pad,file.getAbsolutePath(),title);if(djPanel!=null)djPanel.redraw();}else Toast.makeText(this,problem.isEmpty()?"Audio service unavailable":problem,Toast.LENGTH_LONG).show();});worker.shutdown();
        });
    }

}
