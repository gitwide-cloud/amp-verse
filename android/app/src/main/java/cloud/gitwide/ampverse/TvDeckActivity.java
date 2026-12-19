package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.*;
import android.net.Uri;
import android.os.*;
import android.provider.Settings;
import android.view.*;
import android.widget.*;
import android.text.*;
import androidx.media3.common.*;
import androidx.media3.session.*;
import androidx.media3.session.MediaController;
import com.google.common.util.concurrent.ListenableFuture;
import java.io.File;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/**
 * The TV app (Turntable layout). Top menu, Home, party screen,
 * Library with a queue, Devices.
 * Playback, playlists and panels share the phone app's code paths.
 */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
public final class TvDeckActivity extends Activity {
    private static final String[] PAGES={"Home","Now playing","Library","Playlists","Podcasts","Devices","Settings"};
    private static final int PLAYED=0xfff87171, PLAYING=0xff3ddc84, NEXT=0xfffacc15, QUEUED=0xfffb923c;
    private static final int[] CARD_COLORS={0xff7c3aed,0xff0e7490,0xffb45309,0xffbe123c,0xff334155,0xff15803d};

    private final Handler handler=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private MediaController player;
    private ListenableFuture<MediaController> connection;
    private Appearance colors;
    private LinearLayout root,header,nav,body;
    private TextView status;
    private String page="Home";
    private List<MediaItem> library=new ArrayList<>(),displayed=new ArrayList<>(),mixQueue=new ArrayList<>();
    private JSONObject mixRules=new JSONObject();
    private int generation;
    private boolean active,updating;
    private PodcastsPanel podcasts;
    private CastPanel cast;
    private RemotePanel remote;
    // Views refreshed by the tick; null when their page is not shown.
    private final List<TurntableView> turntables=new ArrayList<>();
    private final List<Button> playButtons=new ArrayList<>();
    private TextView nowSource,nowTitle,nowArtist,nowInfo,nowElapsed,nowLength,nowMix,nowNext,partyPill;
    private ProgressBar nowProgress;
    private Button autoButton;
    private LinearLayout partyControls,queueRows;
    private String queueSignature="";
    private final Runnable hideControls=()->{if(partyControls!=null&&partyControls.getVisibility()==View.VISIBLE){partyControls.setVisibility(View.GONE);if(getCurrentFocus()!=null)getCurrentFocus().clearFocus();}};
    private final Runnable tick=new Runnable(){public void run(){refresh();if(page.equals("Settings")&&(updating||AppUpdate.busy)){message(AppUpdate.status);AppUpdate.installPending(TvDeckActivity.this);}if(active)handler.postDelayed(this,500);}};

    static boolean television(Context context){UiModeManager mode=(UiModeManager)context.getSystemService(UI_MODE_SERVICE);return mode!=null&&mode.getCurrentModeType()==android.content.res.Configuration.UI_MODE_TYPE_TELEVISION;}

    @Override public void onCreate(Bundle state){
        super.onCreate(state);colors=new Appearance(this);
        if(state!=null)page=state.getString("page","Home");
        else{String module=getIntent().getStringExtra("module");if(module!=null){if(module.equals("AMP Player"))page="Now playing";else for(String name:new String[]{"Library","Podcasts","Cast","Remote"})if(module.equals("AMP "+name))page=name;}}
        draw();
    }
    @Override protected void onResume(){super.onResume();PlaylistSync.start(this);PlaylistSync.wake(this);SharedPreferences prefs=getSharedPreferences("updates",0);if(prefs.getBoolean("permission_pending",false)&&getPackageManager().canRequestPackageInstalls())prefs.edit().putBoolean("permission_pending",false).putBoolean("install",true).apply();if(prefs.getBoolean("install",false))updating=true;Modules.installPending(this);}
    @Override protected void onSaveInstanceState(Bundle state){super.onSaveInstanceState(state);state.putString("page",page);}
    @Override protected void onStart(){super.onStart();active=true;show(page,false);
        connection=new MediaController.Builder(this,new SessionToken(this,new ComponentName(this,PlaybackService.class))).buildAsync();
        ListenableFuture<MediaController> pending=connection;
        pending.addListener(()->{if(connection!=pending)return;try{player=pending.get();refresh();}catch(Exception e){message("Playback connection failed. Reopen AMP Verse to retry.");}},getMainExecutor());
        reloadLibrary();handler.post(tick);
    }
    @Override protected void onStop(){active=false;generation++;handler.removeCallbacksAndMessages(null);closePanels();if(connection!=null)MediaController.releaseFuture(connection);connection=null;player=null;super.onStop();}
    @Override protected void onDestroy(){worker.shutdownNow();super.onDestroy();}

    // ---------- small view helpers ----------
    int dp(float n){return Math.round(n*getResources().getDisplayMetrics().density);}
    private boolean animations(){return Settings.Global.getFloat(getContentResolver(),Settings.Global.ANIMATOR_DURATION_SCALE,1f)>0f;}
    private TextView text(String value,int sp,int color){TextView t=new TextView(this);t.setText(value);t.setTextSize(Math.max(16,sp));t.setTextColor(color);return t;}
    private TextView bold(String value,int sp,int color){TextView t=text(value,sp,color);t.setTypeface(Typeface.DEFAULT_BOLD);return t;}
    private GradientDrawable shape(int fill,float radiusDp,int stroke,float strokeDp){GradientDrawable d=new GradientDrawable();d.setColor(fill);d.setCornerRadius(dp(radiusDp));if(strokeDp>0)d.setStroke(dp(strokeDp),stroke);return d;}
    private StateListDrawable focusable(int fill,float radiusDp){StateListDrawable s=new StateListDrawable();s.addState(new int[]{android.R.attr.state_focused},shape(fill,radiusDp,colors.accent,3));s.addState(new int[]{},shape(fill,radiusDp,0,0));return s;}
    /** Focus = accent ring + 6% grow. Nothing else moves. */
    private void grow(View v){v.setOnFocusChangeListener((view,focused)->{float to=focused?1.06f:1f;if(animations())view.animate().scaleX(to).scaleY(to).setDuration(120).start();else{view.setScaleX(to);view.setScaleY(to);}});}
    private Button button(String title,Runnable action){Button b=new Button(this);b.setText(title);b.setAllCaps(false);b.setTextSize(17);b.setTextColor(colors.text);b.setTypeface(Typeface.DEFAULT_BOLD);b.setContentDescription(title);b.setBackground(focusable(lift(colors.surface),12));b.setStateListAnimator(null);b.setMinHeight(dp(52));b.setPadding(dp(18),dp(8),dp(18),dp(8));b.setFocusable(true);grow(b);b.setOnClickListener(v->action.run());return b;}
    private Button primary(String title,Runnable action){Button b=button(title,action);b.setTextColor(readableOn(colors.accent));StateListDrawable s=new StateListDrawable();s.addState(new int[]{android.R.attr.state_focused},shape(colors.accent,12,colors.text,3));s.addState(new int[]{},shape(colors.accent,12,0,0));b.setBackground(s);return b;}
    private int lift(int color){return blend(color,colors.text,.08f);}
    private static int blend(int a,int b,float t){return Color.rgb(Math.round(Color.red(a)+(Color.red(b)-Color.red(a))*t),Math.round(Color.green(a)+(Color.green(b)-Color.green(a))*t),Math.round(Color.blue(a)+(Color.blue(b)-Color.blue(a))*t));}
    private static int readableOn(int color){return (Color.red(color)*299+Color.green(color)*587+Color.blue(color)*114)/1000>140?0xff06121a:Color.WHITE;}
    private LinearLayout column(){LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);return l;}
    private LinearLayout rowLayout(){LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.HORIZONTAL);l.setGravity(Gravity.CENTER_VERTICAL);return l;}
    private LinearLayout.LayoutParams weight(float w){return new LinearLayout.LayoutParams(0,-1,w);}
    private LinearLayout.LayoutParams gap(int width,int height,int top){LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(width,height);p.topMargin=dp(top);return p;}
    private View space(int w,int h){View v=new View(this);v.setLayoutParams(new LinearLayout.LayoutParams(dp(w),dp(h)));return v;}
    private LinearLayout card(int padding){LinearLayout c=column();c.setBackground(shape(colors.surface,16,0,0));c.setPadding(dp(padding),dp(padding),dp(padding),dp(padding));return c;}
    private TextView label(String value){TextView t=bold(value.toUpperCase(Locale.ROOT),14,colors.muted);t.setLetterSpacing(.08f);return t;}
    private ProgressBar progress(){ProgressBar p=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);p.setMax(1000);p.setProgressTintList(ColorStateList.valueOf(colors.accent));p.setProgressBackgroundTintList(ColorStateList.valueOf(lift(colors.surface)));p.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);return p;}
    private TurntableView turntable(){TurntableView t=new TurntableView(this);t.setAccent(colors.accent);turntables.add(t);return t;}
    /** Current page name; used by TvDeckDeviceTest. */
    String page(){return page;}
    private void message(String value){if(status!=null)status.setText(value);}
    private void scroll(View child){ScrollView s=new ScrollView(this);s.setFillViewport(false);s.addView(child);body.addView(s,new LinearLayout.LayoutParams(-1,-1));}
    private void module(String id){body.addView(text("This TV workflow is included in AMP Verse Full.",20,colors.text));body.addView(button("Open / install "+Modules.label(id),()->Modules.open(this,id)),gap(-2,-2,12));}
    private void closePanels(){if(podcasts!=null){podcasts.close();podcasts=null;}if(cast!=null){cast.close();cast=null;}if(remote!=null){remote.close();remote=null;}}
    private androidx.media3.common.Player output(){DjEngine dj=PlaybackService.existingDj();return "dj".equals(PlaybackService.owner())&&dj!=null?dj.decks[dj.fader<.5?0:1]:player;}
    private boolean autoMixOn(){DjEngine d=PlaybackService.existingDj();return d!=null&&d.auto&&"dj".equals(PlaybackService.owner());}

    // ---------- frame: top menu, body, status line ----------
    private void draw(){
        getWindow().setStatusBarColor(colors.background);getWindow().setNavigationBarColor(colors.background);
        root=column();root.setBackgroundColor(colors.background);root.setPadding(dp(48),dp(28),dp(48),dp(18));setContentView(root);
        header=rowLayout();
        TextView brand=bold("ϟ AMP VERSE",22,colors.accent);brand.setLetterSpacing(.08f);header.addView(brand);header.addView(space(28,1));
        nav=rowLayout();
        for(String name:PAGES){Button tab=new Button(this);tab.setText(name);tab.setAllCaps(false);tab.setTextSize(16);tab.setTypeface(Typeface.DEFAULT_BOLD);tab.setTag("tv-deck-nav-"+name);tab.setStateListAnimator(null);tab.setMinHeight(dp(44));tab.setMinimumHeight(dp(44));tab.setPadding(dp(16),0,dp(16),0);tab.setFocusable(true);grow(tab);tab.setOnClickListener(v->show(name,true));LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-2,dp(44));p.rightMargin=dp(6);nav.addView(tab,p);}
        header.addView(nav,new LinearLayout.LayoutParams(0,-2,1));
        header.addView(text("TV · "+BuildConfig.VERSION_NAME,16,colors.muted));
        root.addView(header);
        body=column();root.addView(body,gap(-1,0,20));((LinearLayout.LayoutParams)body.getLayoutParams()).weight=1;
        status=text("D-pad to move · OK to select · Back for Home",16,colors.muted);root.addView(status,gap(-1,-2,8));
    }
    private void styleTabs(){for(int i=0;i<nav.getChildCount();i++){Button tab=(Button)nav.getChildAt(i);boolean selected=tab.getText().toString().equals(menuPage());int fill=selected?colors.text:Color.TRANSPARENT;StateListDrawable s=new StateListDrawable();s.addState(new int[]{android.R.attr.state_focused},shape(selected?fill:lift(colors.background),999,colors.accent,3));s.addState(new int[]{},shape(fill,999,0,0));tab.setBackground(s);tab.setTextColor(selected?colors.background:colors.muted);}}
    /** Sub-pages light up their parent menu item. */
    private String menuPage(){switch(page){case "Cast":case "Remote":return "Devices";case "Offline":return "Playlists";case "Add-ons & Updates":return "Settings";default:return page;}}
    private void focusTab(String name){View tab=nav.findViewWithTag("tv-deck-nav-"+name);if(tab!=null)tab.requestFocus();}

    private void show(String destination,boolean focusContent){
        generation++;closePanels();page=destination;body.removeAllViews();handler.removeCallbacks(hideControls);
        turntables.clear();playButtons.clear();nowSource=nowTitle=nowArtist=nowInfo=nowElapsed=nowLength=nowMix=nowNext=partyPill=null;nowProgress=null;autoButton=null;partyControls=null;queueRows=null;queueSignature="";
        header.setVisibility(page.equals("Now playing")?View.GONE:View.VISIBLE);styleTabs();
        message(page.equals("Now playing")?"Press OK for controls · Back for the menu":"D-pad to move · OK to select · Back for Home");
        switch(page){
            case "Home":drawHome();break;
            case "Now playing":drawParty();break;
            case "Library":drawLibrary();break;
            case "Playlists":drawSharedPlaylists();break;
            case "Offline":drawPlaylists(true);break;
            case "Podcasts":if(!Modules.embedded("podcasts")){module("podcasts");break;}podcasts=new PodcastsPanel(this,colors);scroll(podcasts);break;
            case "Devices":drawDevices();break;
            case "Cast":if(!Modules.embedded("cast")){module("cast");break;}cast=new FullCastPanel(this,colors,castListener());scroll(cast);break;
            case "Remote":if(!Modules.embedded("remote")){module("remote");break;}remote=new RemotePanel(this,colors);scroll(remote);break;
            case "Add-ons & Updates":scroll(new ModuleManager(this));break;
            default:drawSettings();
        }
        if(focusContent&&!page.equals("Now playing"))body.post(()->{List<View> targets=body.getFocusables(View.FOCUS_FORWARD);if(!targets.isEmpty())targets.get(0).requestFocus();});
        refresh();
    }

    // ---------- Home ----------
    private void drawHome(){
        LinearLayout screen=column();scroll(screen);
        LinearLayout hero=rowLayout();hero.setBackground(shape(colors.surface,18,0,0));hero.setPadding(dp(20),dp(20),dp(20),dp(20));hero.setGravity(Gravity.TOP);
        hero.addView(turntable(),new LinearLayout.LayoutParams(dp(150),dp(150)));
        LinearLayout info=column();info.setPadding(dp(20),0,dp(20),0);
        nowSource=bold("",14,colors.accent);nowSource.setLetterSpacing(.06f);info.addView(nowSource);
        nowTitle=bold("Choose music from Library or Playlists",30,colors.text);nowTitle.setMaxLines(2);nowTitle.setEllipsize(TextUtils.TruncateAt.END);info.addView(nowTitle);
        nowArtist=text("",18,colors.muted);nowArtist.setSingleLine(true);nowArtist.setEllipsize(TextUtils.TruncateAt.END);info.addView(nowArtist);
        nowProgress=progress();info.addView(nowProgress,gap(-1,dp(6),18));
        LinearLayout times=rowLayout();nowElapsed=text("0:00",16,colors.muted);nowNext=text("",16,colors.muted);nowNext.setGravity(Gravity.CENTER);nowNext.setSingleLine(true);nowNext.setEllipsize(TextUtils.TruncateAt.END);nowLength=text("--:--",16,colors.muted);
        times.addView(nowElapsed);times.addView(nowNext,new LinearLayout.LayoutParams(0,-2,1));times.addView(nowLength);info.addView(times,gap(-1,-2,6));
        hero.addView(info,new LinearLayout.LayoutParams(0,-2,1));
        LinearLayout actions=column();
        actions.addView(primary("Open party screen",()->show("Now playing",false)),new LinearLayout.LayoutParams(-1,dp(52)));
        Button play=button("Play",this::togglePlay);playButtons.add(play);actions.addView(play,gap(-1,dp(52),10));
        actions.addView(button("Mix next now",this::mixNext),gap(-1,dp(52),10));
        hero.addView(actions,new LinearLayout.LayoutParams(dp(170),-2));
        screen.addView(hero);

        screen.addView(bold("Playlists",20,colors.text),gap(-1,-2,22));
        HorizontalScrollView strip=new HorizontalScrollView(this);strip.setHorizontalScrollBarEnabled(false);strip.setClipToPadding(false);strip.setPadding(dp(6),dp(8),dp(6),dp(8));
        LinearLayout cards=rowLayout();cards.setGravity(Gravity.TOP);strip.addView(cards);screen.addView(strip,gap(-1,-2,4));
        int request=generation;
        worker.execute(()->{JSONArray lists;try{lists=PhonePlaylists.read(this);}catch(Exception e){lists=new JSONArray();}JSONArray found=lists;
            // "On this TV" only when the songs are saved offline here; synced lists that stream say "From server".
            List<String> where=new ArrayList<>();for(int i=0;i<found.length()&&i<12;i++){JSONObject rule=found.optJSONObject(i);boolean offline=false;if(rule!=null&&rule.has("_sync_envelope"))try{offline=LibraryOffline.saved(this,rule)!=null;}catch(Exception ignored){}where.add(rule==null?"":!rule.has("_sync_envelope")||offline?"On this TV":"From server");}
            runOnUiThread(()->{if(!active||request!=generation)return;
                for(int i=0;i<where.size();i++){JSONObject rule=found.optJSONObject(i);if(rule==null)continue;
                    cards.addView(playlistCard(rule.optString("name","Playlist"),rule.optBoolean("smart")?"Smart playlist":"Playlist",where.get(i),CARD_COLORS[i%CARD_COLORS.length],()->openPlaylist(rule,null)));}
                cards.addView(playlistCard("All playlists","Sync, offline and shared","Playlists",0xff334155,()->show("Playlists",true)));
            });});
    }
    private View playlistCard(String name,String meta,String where,int color,Runnable action){
        LinearLayout card=column();card.setFocusable(true);card.setClickable(true);card.setContentDescription(name+", "+meta+", "+where);card.setOnClickListener(v->action.run());
        FrameLayout art=new FrameLayout(this);StateListDrawable s=new StateListDrawable();s.addState(new int[]{android.R.attr.state_focused},shape(color,12,colors.accent,3));s.addState(new int[]{},shape(color,12,0,0));art.setBackground(s);art.setDuplicateParentStateEnabled(true);
        TextView tag=bold(where,14,Color.WHITE);tag.setBackground(shape(0xcc0b0e13,999,0,0));tag.setPadding(dp(10),dp(3),dp(10),dp(3));FrameLayout.LayoutParams tp=new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.START);tp.setMargins(dp(10),0,0,dp(10));art.addView(tag,tp);
        card.addView(art,new LinearLayout.LayoutParams(dp(160),dp(90)));
        TextView title=bold(name,16,colors.text);title.setSingleLine(true);title.setEllipsize(TextUtils.TruncateAt.END);card.addView(title,gap(dp(160),-2,8));
        TextView sub=text(meta,16,colors.muted);sub.setSingleLine(true);sub.setEllipsize(TextUtils.TruncateAt.END);card.addView(sub,new LinearLayout.LayoutParams(dp(160),-2));
        grow(card);LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-2,-2);p.rightMargin=dp(16);card.setLayoutParams(p);return card;
    }

    // ---------- Now playing: full-screen party screen ----------
    private void drawParty(){
        LinearLayout screen=column();body.addView(screen,new LinearLayout.LayoutParams(-1,-1));
        LinearLayout top=rowLayout();TextView brand=bold("ϟ AMP VERSE",18,colors.accent);brand.setLetterSpacing(.08f);top.addView(brand);
        nowSource=text("",16,colors.muted);nowSource.setGravity(Gravity.CENTER);top.addView(nowSource,new LinearLayout.LayoutParams(0,-2,1));
        partyPill=bold("",16,colors.accent);partyPill.setBackground(shape(Color.TRANSPARENT,999,colors.accent,2));partyPill.setPadding(dp(14),dp(4),dp(14),dp(4));top.addView(partyPill);
        screen.addView(top);
        LinearLayout middle=rowLayout();
        middle.addView(turntable(),new LinearLayout.LayoutParams(dp(230),dp(230)));
        LinearLayout info=column();info.setPadding(dp(32),0,0,0);
        nowTitle=bold("Nothing playing",48,colors.text);nowTitle.setMaxLines(2);nowTitle.setEllipsize(TextUtils.TruncateAt.END);info.addView(nowTitle);
        nowArtist=text("",22,colors.muted);nowArtist.setSingleLine(true);nowArtist.setEllipsize(TextUtils.TruncateAt.END);info.addView(nowArtist,gap(-1,-2,4));
        nowInfo=text("",16,colors.muted);info.addView(nowInfo,gap(-1,-2,4));
        info.addView(new SpectrumView(this),gap(-1,dp(56),16));
        nowProgress=progress();info.addView(nowProgress,gap(-1,dp(6),10));
        LinearLayout times=rowLayout();nowElapsed=text("0:00",16,colors.muted);nowMix=text("",16,colors.accent);nowMix.setGravity(Gravity.CENTER);nowLength=text("--:--",16,colors.muted);
        times.addView(nowElapsed);times.addView(nowMix,new LinearLayout.LayoutParams(0,-2,1));times.addView(nowLength);info.addView(times,gap(-1,-2,6));
        middle.addView(info,new LinearLayout.LayoutParams(0,-2,1));
        screen.addView(middle,gap(-1,0,20));((LinearLayout.LayoutParams)middle.getLayoutParams()).weight=1;

        partyControls=rowLayout();partyControls.setVisibility(View.GONE);
        Button play=button("Play",this::togglePlay);playButtons.add(play);
        autoButton=button("Auto Mix · Off",this::toggleAuto);
        Button[] controls={button("Previous",()->{if(player!=null){PlaybackService.switchToPlayer();player.seekToPreviousMediaItem();}}),play,button("Next",this::mixNext),autoButton,button("Mix style",this::chooseMixStyle),button("Fade time",this::fadeTime),button("Menu",()->show("Home",true))};
        for(Button b:controls){LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(0,dp(52),1);p.setMargins(dp(4),0,dp(4),0);partyControls.addView(b,p);}
        screen.addView(partyControls,gap(-1,-2,12));

        LinearLayout next=card(16);next.addView(label("Up next"));nowNext=bold("",18,colors.text);nowNext.setSingleLine(true);nowNext.setEllipsize(TextUtils.TruncateAt.END);next.addView(nowNext,gap(-1,-2,4));
        screen.addView(next,gap(-1,-2,14));
    }
    private void showControls(){if(partyControls==null)return;partyControls.setVisibility(View.VISIBLE);if(!playButtons.isEmpty()&&getCurrentFocus()==null)playButtons.get(playButtons.size()-1).requestFocus();handler.removeCallbacks(hideControls);handler.postDelayed(hideControls,8000);}

    // ---------- Library: songs + queue ----------
    private void drawLibrary(){
        LinearLayout screen=rowLayout();screen.setGravity(Gravity.TOP);body.addView(screen,new LinearLayout.LayoutParams(-1,-1));
        LinearLayout side=column();
        EditText query=new EditText(this);query.setSingleLine(true);query.setHint("Search");query.setTextSize(16);query.setTextColor(colors.text);query.setHintTextColor(colors.muted);query.setContentDescription("Search saved music");query.setBackground(focusable(lift(colors.surface),12));query.setPadding(dp(14),dp(10),dp(14),dp(10));side.addView(query,new LinearLayout.LayoutParams(-1,dp(52)));
        Button options=button("☰  Library",()->MenuSheet.list(this,"Library",new String[]{"Add music folder","Refresh"},(d,n)->{if(n==0)pickFolder();else reloadLibrary();}));options.setContentDescription("Library options: add music folder, refresh");options.setTag("tv-library-options");side.addView(options,gap(-1,dp(52),10));
        side.addView(text("OK on a song, or the remote's menu key, opens its options",14,colors.muted),gap(-1,-2,14));
        screen.addView(side,new LinearLayout.LayoutParams(dp(170),-1));

        ListView list=new ListView(this);list.setDivider(null);list.setDividerHeight(dp(4));list.setItemsCanFocus(false);list.setFocusable(true);list.setSelector(shape(lift(colors.surface),12,colors.accent,3));list.setDrawSelectorOnTop(true);list.setClipToPadding(false);list.setPadding(dp(6),dp(6),dp(6),dp(6));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-1,1);lp.setMargins(dp(20),0,dp(20),0);screen.addView(list,lp);
        List<MediaItem> snapshot=new ArrayList<>(library);displayed=new ArrayList<>(snapshot);
        BaseAdapter adapter=new BaseAdapter(){
            public int getCount(){return displayed.size();}
            public Object getItem(int i){return displayed.get(i);}
            public long getItemId(int i){return i;}
            public View getView(int i,View convert,ViewGroup parent){
                LinearLayout row=convert instanceof LinearLayout?(LinearLayout)convert:songRow();MediaItem item=displayed.get(i);
                ((TextView)row.getChildAt(1)).setText(item.mediaMetadata.title==null?item.mediaId:item.mediaMetadata.title);
                String artist=item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString();double tempo=PhonePlaylists.bpm(TvDeckActivity.this,item);String key=getSharedPreferences("phone-track-details",0).getString(item.mediaId+":key","");
                StringBuilder meta=new StringBuilder(artist);if(tempo>0)meta.append(meta.length()>0?" · ":"").append(Math.round(tempo)).append(" BPM");if(!key.isEmpty())meta.append(meta.length()>0?" · ":"").append(key);
                ((TextView)row.getChildAt(2)).setText(meta);
                TextView status=(TextView)row.getChildAt(3);status.setText(tempo>0?"Analysed":"Waiting");status.setTextColor(tempo>0?0xff86efac:0xfffcd34d);
                row.getChildAt(0).setBackground(shape(CARD_COLORS[Math.abs(item.mediaId.hashCode())%CARD_COLORS.length],6,0,0));
                return row;
            }};
        list.setAdapter(adapter);
        int viewGeneration=generation;
        Runnable filter=()->{String value=query.getText().toString().toLowerCase(Locale.ROOT);worker.execute(()->{List<MediaItem> results=new ArrayList<>();for(MediaItem item:snapshot){String label=(item.mediaMetadata.title==null?item.mediaId:item.mediaMetadata.title.toString())+" "+(item.mediaMetadata.artist==null?"":item.mediaMetadata.artist);if(label.toLowerCase(Locale.ROOT).contains(value))results.add(item);}runOnUiThread(()->{if(!active||generation!=viewGeneration||!value.equals(query.getText().toString().toLowerCase(Locale.ROOT)))return;displayed=results;adapter.notifyDataSetChanged();message(snapshot.isEmpty()?"No saved music yet. Add a folder, or open Playlists for library sync.":displayed.size()+" songs · OK or the menu key opens a song's options");});});};
        query.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int a,int c,int f){}public void onTextChanged(CharSequence s,int a,int b,int c){handler.removeCallbacks(filter);handler.postDelayed(filter,180);}public void afterTextChanged(Editable e){}});filter.run();
        list.setOnItemClickListener((p,v,position,id)->songMenu(new ArrayList<>(displayed),position));
        list.setOnItemLongClickListener((p,v,position,id)->{songMenu(new ArrayList<>(displayed),position);return true;});
        list.setOnKeyListener((v,code,e)->{if(code==KeyEvent.KEYCODE_MENU&&e.getAction()==KeyEvent.ACTION_UP){int at=list.getSelectedItemPosition();if(at>=0&&at<displayed.size()){songMenu(new ArrayList<>(displayed),at);return true;}}return false;});

        LinearLayout queue=card(16);
        LinearLayout head=rowLayout();head.addView(bold("Queue",20,colors.text),new LinearLayout.LayoutParams(0,-2,1));head.addView(button("Clear",this::clearQueue),new LinearLayout.LayoutParams(-2,dp(44)));queue.addView(head);
        queueRows=column();ScrollView rows=new ScrollView(this);rows.addView(queueRows);queue.addView(rows,gap(-1,0,10));((LinearLayout.LayoutParams)rows.getLayoutParams()).weight=1;
        screen.addView(queue,new LinearLayout.LayoutParams(dp(250),-1));
    }
    private LinearLayout songRow(){LinearLayout row=rowLayout();row.setPadding(dp(12),dp(8),dp(12),dp(8));row.setMinimumHeight(dp(52));
        row.addView(new View(this),new LinearLayout.LayoutParams(dp(32),dp(32)));
        TextView title=bold("",18,colors.text);title.setSingleLine(true);title.setEllipsize(TextUtils.TruncateAt.END);title.setPadding(dp(14),0,dp(14),0);row.addView(title,new LinearLayout.LayoutParams(0,-2,1));
        TextView artist=text("",16,colors.muted);artist.setSingleLine(true);artist.setEllipsize(TextUtils.TruncateAt.END);row.addView(artist,new LinearLayout.LayoutParams(dp(220),-2));
        TextView status=text("",14,colors.muted);status.setGravity(Gravity.END);row.addView(status,new LinearLayout.LayoutParams(dp(90),-2));
        return row;}
    /** A song's options on TV: the same ☰ sheet as the phone and desktop. */
    private void songMenu(List<MediaItem> songs,int position){
        MediaItem item=songs.get(position);
        List<MenuSheet.Item> rows=new ArrayList<>();
        rows.add(new MenuSheet.Item("Play now"));
        rows.add(new MenuSheet.Item("Play from here").hint("Plays the list from this song"));
        rows.add(new MenuSheet.Item("Play next"));
        rows.add(new MenuSheet.Item("Add to queue"));
        rows.add(new MenuSheet.Item("Send to Auto Mix").divider().hint("Starts Auto Mix with this song"));
        rows.add(new MenuSheet.Item("Tempo, key and energy…").divider());
        String artist=item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString();
        MenuSheet.show(this,item.mediaMetadata.title==null?item.mediaId:item.mediaMetadata.title.toString(),artist,colors.accent,rows,(d,n)->{
            if(n==5){PhoneLibraryPanel.trackDetails(this,item);return;}
            if(n==4){DjEngine engine=PlaybackService.dj();if(engine==null){message("DJ is starting. Try again in a moment.");return;}if(!engine.startPlaylist(Collections.singletonList(item),null))message(engine.message);else message("Auto Mix started");return;}
            if(n==1){mixRules=new JSONObject();playSongs(songs,position);return;}
            if(player==null){message("Connecting to playback…");return;}
            if(player.getMediaItemCount()==0||n==0&&player.getCurrentMediaItem()==null){mixRules=new JSONObject();playSongs(new ArrayList<>(Collections.singletonList(item)),0);return;}
            int at=player.getCurrentMediaItemIndex()+1;
            if(n==0){player.addMediaItem(at,item);player.seekTo(at,0);player.play();message("Playing now");}
            else if(n==2){player.addMediaItem(at,item);message("Plays next");}
            else{player.addMediaItem(item);message("Added to the queue");}
            queueSignature="";refresh();
        });
    }
    private void queueMenu(int index){
        if(player==null||index>=player.getMediaItemCount())return;MediaItem item=player.getMediaItemAt(index);boolean current=index==player.getCurrentMediaItemIndex();
        List<String> choices=new ArrayList<>(Arrays.asList("Play now","Play again next"));if(!current)choices.add("Remove from queue");
        MenuSheet.list(this,item.mediaMetadata.title==null?item.mediaId:item.mediaMetadata.title,choices.toArray(new String[0]),(d,n)->{
            if(player==null||index>=player.getMediaItemCount())return;
            if(n==0){player.seekTo(index,0);player.play();}
            else if(n==1)player.addMediaItem(player.getCurrentMediaItemIndex()+1,item);
            else player.removeMediaItem(index);
            queueSignature="";refresh();
        });
    }
    private void clearQueue(){if(player==null)return;int current=player.getCurrentMediaItemIndex();int count=player.getMediaItemCount();if(count==0)return;if(current<0){player.clearMediaItems();}else{if(current+1<count)player.removeMediaItems(current+1,count);if(current>0)player.removeMediaItems(0,current);}message("Queue cleared. The playing song keeps playing.");queueSignature="";refresh();}
    private void refreshQueue(){
        if(queueRows==null)return;
        StringBuilder sig=new StringBuilder();int count=player==null?0:player.getMediaItemCount(),current=player==null?-1:player.getCurrentMediaItemIndex();
        sig.append(count).append('/').append(current);for(int i=0;i<count;i++)sig.append('/').append(player.getMediaItemAt(i).mediaId);
        if(sig.toString().equals(queueSignature))return;queueSignature=sig.toString();queueRows.removeAllViews();
        if(count==0){queueRows.addView(text("Nothing queued. Hold OK on a song to add it.",16,colors.muted));return;}
        int from=Math.max(0,current-3),to=Math.min(count,from+40);
        for(int i=from;i<to;i++){final int index=i;MediaItem item=player.getMediaItemAt(i);
            int color=i<current?PLAYED:i==current?PLAYING:i==current+1?NEXT:QUEUED;String state=i<current?"Played":i==current?"Playing now":i==current+1?"Up next":"In queue";
            LinearLayout row=rowLayout();row.setFocusable(true);row.setClickable(true);row.setBackground(focusable(colors.background,10));row.setPadding(dp(10),dp(8),dp(10),dp(8));row.setOnClickListener(v->queueMenu(index));
            View bar=new View(this);bar.setBackground(shape(color,3,0,0));row.addView(bar,new LinearLayout.LayoutParams(dp(5),dp(36)));
            LinearLayout words=column();words.setPadding(dp(10),0,0,0);TextView t=bold(item.mediaMetadata.title==null?item.mediaId:item.mediaMetadata.title.toString(),16,colors.text);t.setSingleLine(true);t.setEllipsize(TextUtils.TruncateAt.END);words.addView(t);words.addView(text(state,16,color));
            row.addView(words,new LinearLayout.LayoutParams(0,-2,1));row.setContentDescription(t.getText()+", "+state);
            queueRows.addView(row,gap(-1,-2,6));}
    }

    // ---------- Devices ----------
    private void drawDevices(){
        LinearLayout screen=rowLayout();screen.setGravity(Gravity.TOP);body.addView(screen,new LinearLayout.LayoutParams(-1,-1));
        LinearLayout left=column();
        left.addView(bold("Play music on",20,colors.text));
        LinearLayout tiles=rowLayout();
        tiles.addView(deviceTile("Speakers and other players","Google Cast, DLNA and AMP players. Cast server playlists.",()->show("Cast",true)),weightRow());
        tiles.addView(deviceTile("Control another AMP device","Use this TV as a remote for a phone, PC or server.",()->show("Remote",true)),weightRow());
        left.addView(tiles,gap(-1,-2,12));
        left.addView(text("Playlists saved on this TV play here even when the server is off. Open Playlists to save music offline.",16,colors.muted),gap(-1,-2,18));
        org.json.JSONArray paired=PlaylistSyncMusic.serverDevices(this);
        if(paired.length()>0){left.addView(bold("Backed up on the server",20,colors.text),gap(-1,-2,22));
            LinearLayout backups=rowLayout();
            for(int i=0;i<paired.length()&&i<4;i++){org.json.JSONObject d=paired.optJSONObject(i);if(d==null)continue;
                int backed=d.optInt("backed_up"),lists=d.optInt("playlists"),waiting=d.optInt("waiting");
                View tile=deviceTile(d.optString("name","Device"),backed+" songs backed up · "+lists+(lists==1?" playlist":" playlists")+(waiting>0?" · "+waiting+" waiting":""),()->{});tile.setTag("tv-device-"+d.optString("device_id"));
                backups.addView(tile,weightRow());}
            left.addView(backups,gap(-1,-2,12));}
        screen.addView(left,new LinearLayout.LayoutParams(0,-2,1));
        LinearLayout side=card(22);
        side.addView(label("This TV"));
        TextView name=bold(DeviceKey.name(this),28,colors.text);side.addView(name,gap(-1,-2,6));
        side.addView(text("Other AMP Verse devices see this name when you cast or pair.",16,colors.muted),gap(-1,-2,8));
        side.addView(button("Rename this TV",()->renameTv(name)),gap(-1,dp(52),18));
        LinearLayout.LayoutParams sp=new LinearLayout.LayoutParams(dp(280),-2);sp.leftMargin=dp(24);screen.addView(side,sp);
    }
    private LinearLayout.LayoutParams weightRow(){LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(0,-2,1);p.rightMargin=dp(14);return p;}
    private View deviceTile(String title,String detail,Runnable action){LinearLayout t=column();t.setFocusable(true);t.setClickable(true);t.setBackground(focusable(colors.surface,16));t.setPadding(dp(20),dp(18),dp(20),dp(18));t.setMinimumHeight(dp(110));t.setOnClickListener(v->action.run());t.setContentDescription(title);
        t.addView(bold(title,18,colors.text));t.addView(text(detail,16,colors.muted),gap(-1,-2,6));grow(t);return t;}
    private void renameTv(TextView shown){EditText input=new EditText(this);input.setSingleLine(true);input.setText(DeviceKey.name(this));input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(DeviceSigning.MAX_NAME)});
        new AlertDialog.Builder(this).setTitle("Rename this TV").setView(input).setPositiveButton("Save",(d,n)->{try{shown.setText(DeviceKey.rename(this,input.getText().toString()));message("Name saved.");}catch(Exception error){message("Could not save the name: "+error.getMessage());}}).setNegativeButton("Back",null).show();}

    // ---------- Settings ----------
    private void drawSettings(){LinearLayout screen=column();scroll(screen);
        screen.addView(button("Appearance",()->MenuSheet.list(this,"Appearance",new String[]{"Classic grey","Modern dark","Modern light"},(d,n)->{getSharedPreferences("settings",0).edit().putString("theme",new String[]{"classic","modern-dark","modern-light"}[n]).apply();colors=new Appearance(this);draw();show("Settings",false);})),gap(-1,dp(56),10));
        screen.addView(button("Add-ons & Updates",()->show("Add-ons & Updates",true)),gap(-1,dp(56),10));
        screen.addView(button("More modules",()->MenuSheet.list(this,"More modules",new String[]{"AMP Lab editor","Standard phone/tablet layout"},(d,n)->{if(n==0){if(Modules.embedded("lab"))startActivity(new Intent(this,cloud.gitwide.ampverse.lab.MainActivity.class));else Modules.open(this,"lab");}else startActivity(new Intent(this,MainActivity.class).putExtra("phone-ui",true));})),gap(-1,dp(56),10));
        screen.addView(text("AMP Verse "+BuildConfig.VERSION_NAME+" · "+BuildConfig.EDITION+" edition",16,colors.muted),gap(-1,-2,18));}

    // ---------- live values ----------
    private void mixNext(){DjEngine d=PlaybackService.existingDj();if("dj".equals(PlaybackService.owner())&&d!=null)d.mixNext();else if(player!=null)player.seekToNextMediaItem();}
    private void refresh(){
        androidx.media3.common.Player p=output();
        MediaItem item=p==null?null:p.getCurrentMediaItem();
        boolean playing=p!=null&&p.isPlaying();
        long position=p==null?0:Math.max(0,p.getCurrentPosition()),duration=p==null?C.TIME_UNSET:p.getDuration();
        float fraction=duration>0&&duration!=C.TIME_UNSET?Math.min(1f,position/(float)duration):0f;
        for(TurntableView t:turntables){t.setArtwork(item==null?null:item.mediaMetadata.artworkData);t.setState(fraction,playing);}
        for(Button b:playButtons)b.setText(playing?"Pause":"Play");
        if(autoButton!=null)autoButton.setText("Auto Mix · "+(autoMixOn()?"On":"Off"));
        String style=mixRules.optString("style","");DjEngine engine=PlaybackService.existingDj();if(autoMixOn()&&engine!=null)style=engine.mixStyle();
        if(nowTitle!=null)nowTitle.setText(item==null?(page.equals("Home")?"Choose music from Library or Playlists":"Nothing playing"):item.mediaMetadata.title==null?item.mediaId:item.mediaMetadata.title);
        if(nowArtist!=null)nowArtist.setText(item==null||item.mediaMetadata.artist==null?"":item.mediaMetadata.artist);
        if(nowSource!=null){String where=item==null?"":(p.getMediaItemCount()>1?"Song "+(p.getCurrentMediaItemIndex()+1)+" of "+p.getMediaItemCount():"");
            nowSource.setText(page.equals("Home")?(item==null?"":("NOW PLAYING"+(autoMixOn()?" · AUTO MIX"+(style.isEmpty()?"":" · "+style.toUpperCase(Locale.ROOT)):""))):where);}
        if(partyPill!=null)partyPill.setText(autoMixOn()?"Auto Mix · "+(style.isEmpty()?"On":style):"Player");
        if(nowInfo!=null)nowInfo.setText(item==null?"":Math.round(PhonePlaylists.bpm(this,item))+" BPM · Energy "+Math.round(PhonePlaylists.energy(this,item)*10)+" of 10");
        if(nowProgress!=null)nowProgress.setProgress(Math.round(fraction*1000));
        if(nowElapsed!=null)nowElapsed.setText(clock(position));
        if(nowLength!=null)nowLength.setText(clock(duration));
        if(nowMix!=null){if(item==null||duration<=0||duration==C.TIME_UNSET)nowMix.setText("");else{long fade=autoMixOn()?getSharedPreferences("dj",0).getInt("fade-seconds",4)*1000L:0;long left=Math.max(0,duration-position-fade);nowMix.setText(autoMixOn()?(left>0?"Mix starts in "+clock(left):"Mixing into the next song"):"Next song in "+clock(duration-position));}}
        if(nowNext!=null){StringBuilder next=new StringBuilder();if(player!=null){int at=player.getCurrentMediaItemIndex();for(int i=at+1;i<player.getMediaItemCount()&&i<=at+3;i++){MediaItem n=player.getMediaItemAt(i);if(next.length()>0)next.append("   ·   ");next.append(n.mediaMetadata.title==null?n.mediaId:n.mediaMetadata.title);if(n.mediaMetadata.artist!=null)next.append(" – ").append(n.mediaMetadata.artist);}}
            nowNext.setText(next.length()==0?(page.equals("Home")?"":"Nothing queued after this song"):(page.equals("Home")?"Up next: ":"")+next);}
        refreshQueue();
    }

    // ---------- keys ----------
    @Override public boolean dispatchKeyEvent(KeyEvent e){
        if(page.equals("Now playing")&&e.getAction()==KeyEvent.ACTION_DOWN&&partyControls!=null){
            int key=e.getKeyCode();
            if(partyControls.getVisibility()!=View.VISIBLE&&(key==KeyEvent.KEYCODE_DPAD_CENTER||key==KeyEvent.KEYCODE_ENTER||key==KeyEvent.KEYCODE_DPAD_UP||key==KeyEvent.KEYCODE_DPAD_DOWN||key==KeyEvent.KEYCODE_DPAD_LEFT||key==KeyEvent.KEYCODE_DPAD_RIGHT)){showControls();return true;}
            if(partyControls.getVisibility()==View.VISIBLE){handler.removeCallbacks(hideControls);handler.postDelayed(hideControls,8000);}
        }
        return media(e)||super.dispatchKeyEvent(e);
    }
    @Override public void onBackPressed(){
        if(partyControls!=null&&partyControls.getVisibility()==View.VISIBLE){hideControls.run();return;}
        switch(page){
            case "Cast":case "Remote":show("Devices",false);focusTab("Devices");return;
            case "Offline":show("Playlists",false);focusTab("Playlists");return;
            case "Add-ons & Updates":show("Settings",false);focusTab("Settings");return;
            case "Home":super.onBackPressed();return;
            default:String from=page;show("Home",false);focusTab(from.equals("Now playing")?"Home":from);
        }
    }
    private CastPanel.Listener castListener(){return new CastPanel.Listener(){public boolean playlistSyncAvailable(){return true;}public void playlistSync(CastClient selected){selected.withPrivateAuthorization((base,secret,server,library)->PlaylistSyncUi.authorize(TvDeckActivity.this,base,secret,server,library));}public void listen(String url,String name){if(player==null){cast.phoneFeedback("Playback service is still connecting. Try Listen again.");return;}PlaybackService.switchToPlayer();player.setMediaItem(new MediaItem.Builder().setMediaId("amp-radio").setUri(url).setMediaMetadata(new MediaMetadata.Builder().setTitle(name).build()).build());player.prepare();player.play();message("Listening requested on the TV");cast.phoneFeedback("TV listening requested; host source is unchanged.");}public void stopListening(){if(player!=null&&player.getCurrentMediaItem()!=null&&("amp-radio".equals(player.getCurrentMediaItem().mediaId)||PrivateLibraryPlayback.owns(player.getCurrentMediaItem()))){player.stop();cast.phoneFeedback("Stopped listening on this TV.");}else cast.phoneFeedback("This TV is already stopped.");}public void playlist(List<MediaItem> songs){playSongs(songs,0);}};}

    // ---------- playback, playlists and panels ----------
    private void chooseMixStyle(){
        DjEngine engine=PlaybackService.existingDj();
        String selected=engine!=null&&"dj".equals(PlaybackService.owner())?engine.mixStyle():mixRules.optString("style","Steady");
        String[] styles={"Chill","Steady","Hype"};int checked=Arrays.asList(styles).indexOf(selected);
        new AlertDialog.Builder(this).setTitle("Auto Mix energy").setSingleChoiceItems(styles,Math.max(0,checked),(dialog,which)->{
            try{mixRules.put("style",styles[which]);}catch(JSONException error){message("Could not save the mix style.");return;}
            DjEngine current=PlaybackService.existingDj();
            if(current!=null&&"dj".equals(PlaybackService.owner()))current.mixStyle(styles[which]);
            message("Auto Mix style: "+styles[which]);dialog.dismiss();
        }).setNegativeButton("Back",null).show();
    }
    private void togglePlay(){androidx.media3.common.Player p=output();if(p==null){message("Connecting to playback…");return;}DjEngine d=PlaybackService.existingDj();if("dj".equals(PlaybackService.owner())&&d!=null){if(d.active(0)||d.active(1)){d.pauseAll();message("Mix paused; Auto Mix is off.");}else d.play(d.fader<.5?0:1);}else if(p.isPlaying())p.pause();else if(p.getMediaItemCount()>0){if(p.getPlaybackState()==androidx.media3.common.Player.STATE_ENDED)p.seekToDefaultPosition();p.prepare();p.play();}else show("Library",true);refresh();}
    private void toggleAuto(){if(!Modules.embedded("dj")){module("dj");return;}if(player==null){message("Connecting to playback…");return;}DjEngine d=PlaybackService.dj();if(d==null)return;if(d.auto)d.auto(false);else{List<MediaItem> songs=new ArrayList<>(mixQueue);if(songs.isEmpty())for(int i=0;i<player.getMediaItemCount();i++)songs.add(player.getMediaItemAt(i));if(songs.isEmpty()){message("Choose a playlist or song before turning on Auto Mix.");return;}MediaItem current=player.getCurrentMediaItem();long position=player.getCurrentPosition();boolean continuing=player.isPlaying()&&current!=null;
            d.pauseAll();d.queue(songs,mixRules);
            if(continuing){PlaybackService.claimDj();d.load(0,current,position);d.play(0);}
            d.auto(true);}message(d.message);refresh();}
    private void fadeTime(){String[] choices={"1 second","2 seconds","3 seconds","4 seconds","6 seconds","8 seconds"};int[] values={1,2,3,4,6,8};MenuSheet.list(this,"Crossfade duration",choices,(d,n)->{getSharedPreferences("dj",0).edit().putInt("fade-seconds",values[n]).apply();DjEngine engine=PlaybackService.existingDj();if(engine!=null)engine.fadeSeconds(values[n]);message("Crossfade saved: "+choices[n]);});}
    private static String clock(long value){if(value<0||value==C.TIME_UNSET)return "--:--";long s=value/1000;return String.format(Locale.ROOT,"%d:%02d",s/60,s%60);}
    private void reloadLibrary(){message("Loading saved music…");worker.execute(()->{try{List<MediaItem> songs=LibraryStore.read(this);LinkedHashMap<String,MediaItem> all=new LinkedHashMap<>();for(MediaItem s:songs)all.put(s.mediaId,s);for(MediaItem s:RadioOffline.all(this))all.putIfAbsent(s.mediaId,s);runOnUiThread(()->{if(!active)return;library=new ArrayList<>(all.values());if(page.equals("Library"))show("Library",false);else message(library.size()+" saved songs · D-pad to browse");});}catch(Exception error){runOnUiThread(()->{if(active)message("Library could not load: "+error.getMessage()+". Retry from Library.");});}});}
    private void drawSharedPlaylists(){
        body.addView(button("Previously saved station albums",()->show("Offline",true)));
        scroll(new PhoneLibraryPanel(this,colors,new PhoneLibraryPanel.Host(){
            public void play(List<MediaItem> items){mixRules=new JSONObject();playSongs(items,0);}
            public void dj(List<MediaItem> items,JSONObject rules){
                if(!Modules.embedded("dj")){module("dj");return;}
                DjEngine engine=PlaybackService.dj();
                if(engine==null){message("Playback is still connecting. Try Send to DJ again.");return;}
                if(engine.startPlaylist(items,rules)){
                    mixQueue=new ArrayList<>(items);mixRules=rules;
                    show("Now playing",false);message("Auto Mix playing on this TV");
                }else message(engine.message);
            }
        }));
    }
    private void drawPlaylists(boolean offline){
        if(!offline)body.addView(button("Offline / synced playlists",()->show("Offline",true)));
        LinearLayout rows=new LinearLayout(this);rows.setOrientation(LinearLayout.VERTICAL);ScrollView scroll=new ScrollView(this);scroll.addView(rows);body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        message("Loading playlists…");int request=generation;
        worker.execute(()->{List<String> names=new ArrayList<>();List<JSONObject> rules=new ArrayList<>();List<File> folders=new ArrayList<>();String failure="";
            try{if(offline){for(File folder:RadioOffline.albums(this)){JSONObject album=RadioOffline.album(folder);names.add(album.optString("name",album.optString("station",folder.getName())));folders.add(folder);rules.add(null);}}
                else{JSONArray lists=PhonePlaylists.read(this);for(int i=0;i<lists.length();i++){JSONObject rule=lists.getJSONObject(i);names.add(rule.optString("name","Playlist")+(rule.optBoolean("smart")?" · Smart playlist":""));rules.add(rule);folders.add(null);}}}
            catch(Exception e){failure=e.getMessage();}String error=failure;
            runOnUiThread(()->{if(!active||request!=generation)return;message(error.isEmpty()?(names.isEmpty()?"No playlists saved on this TV yet. Open Playlists to download music for offline playback.":"Choose a playlist to play; enable Auto Mix in Player if wanted."):"Could not read playlists: "+error);
                for(int i=0;i<names.size();i++){final int n=i;rows.addView(button(names.get(i),()->openPlaylist(rules.get(n),folders.get(n))));}});
        });
    }
    private void openPlaylist(JSONObject rule,File folder){message("Preparing selected playlist…");int request=generation;worker.execute(()->{try{List<MediaItem> songs=folder==null?PhonePlaylists.tracks(this,rule):RadioOffline.items(folder);runOnUiThread(()->{if(active&&request==generation){try{LibraryOffline.requireCurrent(this,songs);mixRules=rule==null?new JSONObject():rule;playSongs(songs,0);}catch(Exception error){message(error.getMessage());}}});}catch(Exception e){runOnUiThread(()->{if(active&&request==generation)message("Playlist unavailable: "+e.getMessage());});}});}
    private void playSongs(List<MediaItem> songs,int at){try{LibraryOffline.requireCurrent(this,songs);}catch(Exception error){message(error.getMessage());return;}if(player==null){message("Connecting to playback. Try again shortly.");return;}if(songs.isEmpty()){message("This playlist has no accessible songs. Check its saved sources or sync it from Playlists.");return;}PlaybackService.switchToPlayer();mixQueue=new ArrayList<>(songs.subList(at,songs.size()));player.setMediaItems(songs,at,0);player.setRepeatMode(androidx.media3.common.Player.REPEAT_MODE_OFF);player.prepare();player.play();show("Now playing",false);message("Playing on this TV");}
    private void pickFolder(){try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION),80);}catch(ActivityNotFoundException e){message("This TV has no folder picker. Install a TV document picker or open Playlists for library sync.");}}
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);if(request!=80||result!=RESULT_OK||data==null||data.getData()==null)return;
        Uri tree=data.getData();
        if((data.getFlags()&Intent.FLAG_GRANT_READ_URI_PERMISSION)==0){message("This folder did not grant read access. Choose a readable media source.");return;}
        try{getContentResolver().takePersistableUriPermission(tree,Intent.FLAG_GRANT_READ_URI_PERMISSION);}catch(SecurityException e){message("Cannot keep access to this folder. Choose a readable media source.");return;}
        message("Importing folder and subfolders…");
        worker.execute(()->{try{
            LibraryStore.Snapshot snapshot=LibraryStore.snapshot(this);List<MediaItem> items=snapshot.items;Set<String> ids=new HashSet<>();for(MediaItem song:items)ids.add(song.mediaId);
            List<Uri> songs=FolderScanner.scan(getContentResolver(),tree);String warning="";try{FolderScanner.catalog(this,tree);}catch(Exception error){warning="Some saved preparation could not be read.";}
            SharedPreferences.Editor sources=getSharedPreferences("import-sources",0).edit(),folders=getSharedPreferences("phone-folders",0).edit();
            int skipped=0;
            for(Uri song:songs){if(Thread.currentThread().isInterrupted())return;try{
                String preparation=null;try{preparation=FolderScanner.preparation(getContentResolver(),tree,song);}catch(Exception error){warning="Some saved preparation could not be read.";}
                MediaItem item=LibraryStore.reference(this,song,song.getLastPathSegment(),preparation);
                if(ids.add(item.mediaId))items.add(item);
                sources.putString(song.toString(),item.mediaId);folders.putString(item.mediaId,android.provider.DocumentsContract.getTreeDocumentId(tree));
            }catch(Exception error){skipped++;}}
            LibraryStore.write(this,snapshot,items);sources.apply();folders.apply();String report=items.size()+" indexed songs"+(skipped>0?" · "+skipped+" files skipped":"")+(warning.isEmpty()?"":" · "+warning);
            runOnUiThread(()->{if(active){reloadLibrary();message(report);}});
        }catch(Exception error){runOnUiThread(()->{if(active)message("Folder import failed: "+error.getMessage()+". Existing music was kept.");});}});
    }
    /** Remote media keys work on every screen. */
    private boolean media(KeyEvent e){if(e.getAction()==KeyEvent.ACTION_DOWN&&e.getRepeatCount()==0){switch(e.getKeyCode()){case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:togglePlay();return true;case KeyEvent.KEYCODE_MEDIA_PLAY:androidx.media3.common.Player p=output();if(p!=null){p.prepare();p.play();}return true;case KeyEvent.KEYCODE_MEDIA_PAUSE:DjEngine paused=PlaybackService.existingDj();if("dj".equals(PlaybackService.owner())&&paused!=null)paused.pauseAll();else if(player!=null)player.pause();return true;case KeyEvent.KEYCODE_MEDIA_STOP:DjEngine stopped=PlaybackService.existingDj();if("dj".equals(PlaybackService.owner())&&stopped!=null)stopped.pauseAll();else if(player!=null)player.stop();return true;case KeyEvent.KEYCODE_MEDIA_NEXT:DjEngine d=PlaybackService.existingDj();if("dj".equals(PlaybackService.owner())&&d!=null)d.mixNext();else if(player!=null)player.seekToNextMediaItem();return true;case KeyEvent.KEYCODE_MEDIA_PREVIOUS:if(player!=null)player.seekToPreviousMediaItem();return true;default:break;}}return false;}
}
