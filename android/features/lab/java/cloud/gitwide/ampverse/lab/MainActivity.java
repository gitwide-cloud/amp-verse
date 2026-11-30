// Derived from MP3 Lab (MIT). Copyright (c) 2026 MP3 Lab contributors.
package cloud.gitwide.ampverse.lab;

import cloud.gitwide.ampverse.R;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.media.MediaMetadataRetriever;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.database.Cursor;
import android.view.View;
import android.widget.*;
import java.io.*;
import java.util.Locale;
import com.arthenica.ffmpegkit.FFmpegKit;
import com.arthenica.ffmpegkit.ReturnCode;

public class MainActivity extends Activity {
    private String themeId;
    static final int PICK=10, SAVE=11;
    void openModule(String name){
        SessionStore.save(this);
        String target=name.equals("Settings")?"cloud.gitwide.ampverse.SettingsActivity":"cloud.gitwide.ampverse.MainActivity";
        Intent intent=new Intent().setClassName("cloud.gitwide.ampverse",target)
            .addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT|Intent.FLAG_ACTIVITY_SINGLE_TOP);
        if(!name.equals("Settings"))intent.putExtra("module",name);
        try{startActivity(intent);}catch(android.content.ActivityNotFoundException error){report("Install AMP Player to open "+name+". Your Lab edit is saved.");}
    }
    void showModules(View anchor){
        PopupMenu menu=new PopupMenu(this,anchor);
        for(String name:new String[]{"AMP Player","AMP Library","AMP DJ","AMP Lab","AMP Cast","AMP Remote","AMP Podcasts","Settings"})menu.getMenu().add(name);
        menu.setOnMenuItemClickListener(item->{String name=item.getTitle().toString();if(!name.equals("AMP Lab"))openModule(name);return true;});menu.show();
    }
    View moduleMenu(){
        LinearLayout header=new LinearLayout(this);header.setGravity(android.view.Gravity.CENTER_VERTICAL);header.setBackground(Retro.plate(false));
        Button brand=new Button(this);brand.setText("ϟ AMP VERSE  |  AMP Lab ▾");Retro.button(brand);brand.setTag("lab-module-menu");brand.setGravity(android.view.Gravity.START|android.view.Gravity.CENTER_VERTICAL);brand.setContentDescription("Switch AMP Verse app. Current app: AMP Lab");brand.setOnClickListener(v->showModules(brand));header.addView(brand,new LinearLayout.LayoutParams(0,-2,1));
        Button more=new Button(this);more.setText("⋮");Retro.button(more);more.setContentDescription("More apps and settings");more.setOnClickListener(v->showModules(more));header.addView(more,new LinearLayout.LayoutParams(dp(48),-2));return header;
    }
    View navigation(){
        LinearLayout bar=new LinearLayout(this);bar.setTag("lab-navigation");
        String[] labels={"Player","Library","DJ","Devices"};
        for(String label:labels){Button tab=new Button(this);tab.setText(label);Retro.button(tab);tab.setTextSize(14);tab.setContentDescription("Open "+label);tab.setTag("lab-nav-"+label.toLowerCase(Locale.ROOT));tab.setOnClickListener(v->openModule(label.equals("Devices")?"AMP Cast":"AMP "+label));bar.addView(tab,new LinearLayout.LayoutParams(0,-2,1));}return bar;
    }
    static final int BG=0xff1d2027, PANEL=0xff303640, LED=0xff90f569;
    final Handler handler=new Handler(Looper.getMainLooper());
    LinearLayout root;
    TextView status,filename,clock,gainLabel,fadeInLabel,fadeOutLabel,selectionLabel;
    Button trimIn,trimOut,previewMode;
    SeekBar inBar,outBar,gainBar,fadeInBar,fadeOutBar;
    CheckBox normalize;
    File input;
    String name="song";
    double duration=0,start=0,end=0,fadeIn=0,fadeOut=0,gainDb=0;
    MediaPlayer player;
    volatile boolean busy;
    volatile boolean foreground;
    private android.media.AudioManager focusManager;
    private android.media.AudioFocusRequest previewFocus;
    private Uri completedDownload;
    private final Runnable openCompletedDownload=new Runnable(){public void run(){if(isDestroyed()||!foreground||completedDownload==null)return;if(busy){handler.postDelayed(this,150);return;}Uri source=completedDownload;completedDownload=null;openSource(source);}};
    boolean focusPreview(){if(!foreground)return false;if(focusManager==null)focusManager=(android.media.AudioManager)getSystemService(AUDIO_SERVICE);if(previewFocus==null)previewFocus=new android.media.AudioFocusRequest.Builder(android.media.AudioManager.AUDIOFOCUS_GAIN_TRANSIENT).setAudioAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).setContentType(android.media.AudioAttributes.CONTENT_TYPE_MUSIC).build()).setOnAudioFocusChangeListener(change->{if(change<0)stop();},handler).build();return focusManager.requestAudioFocus(previewFocus)==android.media.AudioManager.AUDIOFOCUS_REQUEST_GRANTED;}
    void releasePreviewFocus(){if(focusManager!=null&&previewFocus!=null)focusManager.abandonAudioFocusRequest(previewFocus);}
    UrlDownload urlDownload;
    TextView urlStatus;
    Button downloadButton, cancelDownload, openDownload;
    File downloadedSource;
    MobileTimeline timeline;
    void timelineSection(){if(timeline==null)timeline=new MobileTimeline(this);timeline.attach();}
    String lastExportedEdit="";
    Uri pendingSource;
    String editSignature(){return input==null?"":input.getName()+"|"+start+"|"+end+"|"+fadeIn+"|"+fadeOut+"|"+gainDb+"|"+(normalize!=null&&normalize.isChecked());}
    boolean hasEdits(){return input!=null&&(start>.001||Math.abs(end-duration)>.001||fadeIn>0||fadeOut>0||Math.abs(gainDb)>.001||(normalize!=null&&normalize.isChecked()))&&!editSignature().equals(lastExportedEdit);}
    void openSource(Uri uri){
        if(busy||urlDownload!=null)return;
        if(hasEdits())new android.app.AlertDialog.Builder(this).setTitle("Keep your current edit?")
            .setMessage("Export it before opening another source. The downloaded original will stay in AMP Lab downloads.")
            .setPositiveButton("Export edit",(d,w)->{pendingSource=uri;save();})
            .setNeutralButton("Discard edits and open",(d,w)->{pendingSource=null;load(uri);}).setNegativeButton("Keep editing",(d,w)->pendingSource=null).show();
        else load(uri);
    }
    void urlSection(){
        LinearLayout form=column(),linkForm=column(),localForm=column();
        LinearLayout tabs=new LinearLayout(this);Button linkTab=new Button(this),localTab=new Button(this);linkTab.setText("Music link");localTab.setText("Local file");Retro.button(linkTab);Retro.button(localTab);linkTab.setSelected(true);linkTab.setTextColor(Retro.CYAN);tabs.addView(linkTab,new LinearLayout.LayoutParams(0,-2,1));tabs.addView(localTab,new LinearLayout.LayoutParams(0,-2,1));add(form,tabs);add(form,linkForm);add(form,localForm);localForm.setVisibility(View.GONE);
        button(localForm,"Open local audio",v->pick());add(localForm,label("Choose audio from this phone or a connected drive. Your original stays unchanged.",14,Retro.appearance.muted));
        linkTab.setOnClickListener(v->{linkForm.setVisibility(View.VISIBLE);localForm.setVisibility(View.GONE);linkTab.setSelected(true);localTab.setSelected(false);linkTab.setTextColor(Retro.CYAN);localTab.setTextColor(Retro.appearance.muted);});
        localTab.setOnClickListener(v->{linkForm.setVisibility(View.GONE);localForm.setVisibility(View.VISIBLE);localTab.setSelected(true);linkTab.setSelected(false);localTab.setTextColor(Retro.CYAN);linkTab.setTextColor(Retro.appearance.muted);});
        EditText url=new EditText(this);url.setSingleLine(true);url.setHint("Paste a music link");url.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_VARIATION_URI);url.setTextColor(Retro.appearance.text);url.setHintTextColor(Retro.appearance.muted);url.setContentDescription("Music URL");url.setMinHeight(dp(48));LinearLayout entry=new LinearLayout(this);entry.addView(url,new LinearLayout.LayoutParams(0,-2,1));add(linkForm,entry);
        LinearLayout urlActions=new LinearLayout(this);Button paste=new Button(this),inspect=new Button(this);paste.setText("Paste");inspect.setText("Inspect link");Retro.button(paste);Retro.button(inspect);entry.addView(paste,new LinearLayout.LayoutParams(-2,-2));urlActions.addView(inspect,new LinearLayout.LayoutParams(0,-2,1));add(linkForm,urlActions);
        url.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence text,int start,int before,int count){String source="Music";try{source=ImportUrl.provider(text.toString()).label;}catch(Exception ignored){}linkTab.setText(source+" link");url.setContentDescription(source+" song URL");}
            public void afterTextChanged(android.text.Editable text){}
        });
        paste.setOnClickListener(v->{android.content.ClipboardManager clipboard=(android.content.ClipboardManager)getSystemService(CLIPBOARD_SERVICE);if(clipboard.hasPrimaryClip()&&clipboard.getPrimaryClip().getItemCount()>0)url.setText(clipboard.getPrimaryClip().getItemAt(0).coerceToText(this));});
        inspect.setOnClickListener(v->{if(busy||urlDownload!=null)return;final String link;try{link=ImportUrl.normalize(url.getText().toString());}catch(Exception error){urlStatus.setText(error.getMessage());return;}inspectUrl(link);});

        downloadButton=button(linkForm,"Download MP3",v->{
            if(busy||urlDownload!=null)return;
            final String link;try{link=ImportUrl.normalize(url.getText().toString());}catch(Exception error){urlStatus.setText(error.getMessage());return;}
            new android.app.AlertDialog.Builder(this).setTitle("Download into AMP Lab?")
                .setMessage("Only download audio you own or have permission to use. One song will be downloaded, then opened for editing. The original MP3 is kept separately.")
                .setPositiveButton("Download",(dialog,which)->beginDownload(link)).setNegativeButton("Cancel",null).show();
        });
        linkForm.removeView(downloadButton);urlActions.addView(downloadButton,new LinearLayout.LayoutParams(0,-2,1));add(form,label("MP3 · 256 kbps · One song per link. Conversion does not improve source quality.",14,Retro.appearance.muted));
        urlStatus=label("YouTube, downloadable Suno audio, SoundCloud or Bandcamp. One song per link.",13,Retro.appearance.muted);add(form,urlStatus);
        cancelDownload=button(form,"Cancel download",v->{if(urlDownload!=null){urlStatus.setText("Cancelling…");urlDownload.cancel();}});cancelDownload.setVisibility(View.GONE);
        openDownload=button(form,"Open downloaded MP3",v->{if(downloadedSource!=null)openSource(Uri.fromFile(downloadedSource));});openDownload.setVisibility(View.GONE);
        button(form,"Downloaded audio",v->{File[] files=new File(getFilesDir(),"AMP Lab/downloads").listFiles((folder,name)->name.endsWith(".mp3"));if(files==null||files.length==0){urlStatus.setText("No completed downloads yet.");return;}java.util.Arrays.sort(files,(a,b)->Long.compare(b.lastModified(),a.lastModified()));String[] names=new String[files.length];for(int i=0;i<files.length;i++)names[i]=files[i].getName();new android.app.AlertDialog.Builder(this).setTitle("Original downloaded MP3s").setItems(names,(d,n)->openSource(Uri.fromFile(files[n]))).setNegativeButton("Close",null).show();});
        Retro.primary(downloadButton,Retro.CYAN);addSection("IMPORT AUDIO",form);
    }
    void beginDownload(String link){
        downloadButton.setEnabled(false);cancelDownload.setVisibility(View.VISIBLE);openDownload.setVisibility(View.GONE);
        urlDownload=new UrlDownload(this,new UrlDownload.Listener(){
            public void progress(String value){handler.post(()->{if(!isDestroyed())urlStatus.setText(value);});}
            public void ready(File source){UrlDownload finished=urlDownload;handler.post(()->{urlDownload=null;if(isDestroyed())return;downloadedSource=source;downloadButton.setEnabled(true);cancelDownload.setVisibility(View.GONE);openDownload.setVisibility(View.VISIBLE);urlStatus.setText("Saved original MP3: "+source.getName());if(finished!=null&&finished.cancelled()){urlStatus.setText("Cancelled. The completed MP3 was kept in Downloaded audio.");return;}completedDownload=Uri.fromFile(source);handler.post(openCompletedDownload);});}
            public void failed(String message){handler.post(()->{urlDownload=null;if(isDestroyed())return;downloadButton.setText("Retry download");downloadButton.setEnabled(true);cancelDownload.setVisibility(View.GONE);urlStatus.setText(message);});}
        });urlDownload.start(link);
    }
    void inspectUrl(String link){downloadButton.setEnabled(false);cancelDownload.setVisibility(View.VISIBLE);urlDownload=new UrlDownload(this,new UrlDownload.Listener(){
        public void progress(String value){handler.post(()->{if(!isDestroyed())urlStatus.setText(value);});}
        public void ready(File file){}
        public void failed(String message){handler.post(()->{urlDownload=null;if(isDestroyed())return;downloadButton.setEnabled(true);cancelDownload.setVisibility(View.GONE);urlStatus.setText(message);});}
        public void inspected(org.json.JSONObject info){handler.post(()->{urlDownload=null;if(isDestroyed())return;downloadButton.setEnabled(true);cancelDownload.setVisibility(View.GONE);urlStatus.setText(info.optString("title","Audio")+(info.optDouble("duration",0)>0?" · "+time(info.optDouble("duration")):"")+"\nOne song · MP3 256 kbps · ready to download");});}
    });urlDownload.inspect(link);}
    volatile int previewGeneration;
    Retro.Wave waveformView;
    float[] waveform=new float[0];
    double peakDb=Double.NaN;
    TextView clipLabel;
    boolean editedPreview=true;
    Retro.Meter meter;
    ScrollView editorScroll;
    TextView zoomLabel;
    Button inTarget,outTarget,seekTarget;
    double playbackStart,playbackEnd,pendingSeek;
    final Runnable checkpoint=()->SessionStore.save(this);
    final Runnable playbackTick=new Runnable(){public void run(){
        if(player!=null&&waveformView!=null){try{waveformView.position=playbackStart+player.getCurrentPosition()/1000.0;waveformView.invalidate();clock.setText(time(waveformView.position)+" / "+time(duration));if(meter!=null)meter.invalidate();}catch(IllegalStateException ignored){}}
        handler.postDelayed(this,80);
    }};
    int dp(int x){return (int)(x*getResources().getDisplayMetrics().density);}
    TextView label(String text,int size,int color) {
        TextView v=new TextView(this);v.setText(text);v.setTextSize(size);Retro.text(v);v.setTextColor(color);v.setPadding(dp(4),dp(4),dp(4),dp(4));return v;
    }
    LinearLayout column(){LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);return l;}
    void add(LinearLayout l,View v){l.addView(v,new LinearLayout.LayoutParams(-1,-2));}
    void addSection(String heading,View body){
        LinearLayout block=column();block.setPadding(dp(10),dp(5),dp(10),dp(8));block.setBackground(Retro.plate(false));
        TextView title=label(heading,18,Retro.CYAN);title.setTypeface(null,android.graphics.Typeface.BOLD);add(block,title);add(block,body);
        LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-1,-2);p.bottomMargin=dp(6);root.addView(block,p);
    }
    SeekBar seek(LinearLayout parent,int initial,java.util.function.IntConsumer callback){
        SeekBar b=new SeekBar(this);b.setMax(1000);b.setProgress(initial);
        b.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            public void onProgressChanged(SeekBar bar,int progress,boolean fromUser){if(fromUser)callback.accept(progress);}
            public void onStartTrackingTouch(SeekBar bar){}
            public void onStopTrackingTouch(SeekBar bar){}
        });
        Retro.seek(b,Math.max(1,dp(1)));add(parent,b);return b;
    }
    Button button(LinearLayout l,String title,View.OnClickListener onClick){
        Button b=new Button(this);b.setText(title);Retro.button(b);b.setOnClickListener(onClick);
        LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-1,-2);p.setMargins(dp(3),dp(3),dp(3),dp(3));l.addView(b,p);return b;
    }
    @Override public void onCreate(Bundle state){super.onCreate(state);if(cloud.gitwide.ampverse.BuildConfig.DEBUG&&getIntent().getBooleanExtra("amp-test-keep-awake",false))getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);Retro.configure(this);themeId=getSharedPreferences("settings",MODE_PRIVATE).getString("theme","classic");RetroLayout.create(this);
        if(!SessionStore.restore(this,state==null?null:state.getString("editingSession"))&&state!=null)SessionStore.restore(this,null);
    }
    void scheduleSessionSave(){handler.removeCallbacks(checkpoint);if(input!=null)handler.postDelayed(checkpoint,180);}
    void refreshZoom(){
        if(zoomLabel!=null)zoomLabel.setText(String.format(Locale.US,"%.1f×   %s – %s",waveformView.zoom,time(waveformView.viewStart),time(waveformView.visibleEnd())));
        if(inTarget!=null){inTarget.setText("IN  "+time(start));outTarget.setText("OUT  "+time(end));seekTarget.setText(waveformView.placing?"Seek":"Seek *");}
    }
    String time(double s){
        int seconds=(int)Math.max(0,s);
        return String.format(Locale.US,"%d:%06.3f",seconds/60,s-(seconds/60)*60);
    }
    void refresh(){
        start=Math.max(0,Math.min(duration,start));end=Math.max(start,Math.min(duration,end));gainDb=Math.max(-24,Math.min(12,gainDb));fadeIn=Math.max(0,fadeIn);fadeOut=Math.max(0,fadeOut);
        double len=Math.max(0,end-start);
        fadeIn=Math.min(fadeIn,len);
        fadeOut=Math.min(fadeOut,Math.max(0,len-fadeIn));
        if(fadeInBar!=null)fadeInBar.setProgress((int)(fadeIn/30*1000));
        if(fadeOutBar!=null)fadeOutBar.setProgress((int)(fadeOut/30*1000));
        if(duration>0){inBar.setProgress((int)(start/duration*1000));outBar.setProgress((int)(end/duration*1000));}
        if(clock!=null)clock.setText(time(start)+" / "+time(duration));
        if(fadeInLabel!=null)fadeInLabel.setText(String.format(Locale.US,"Fade In  %.2f s",fadeIn));
        if(fadeOutLabel!=null)fadeOutLabel.setText(String.format(Locale.US,"Fade Out  %.2f s",fadeOut));
        if(gainLabel!=null)gainLabel.setText(String.format(Locale.US,"Gain: %+.1f dB",gainDb));
        if(previewMode!=null)previewMode.setText(editedPreview?"A/B preview · Edited":"A/B preview · Original");
        if(trimIn!=null)trimIn.setText("IN  "+time(start));
        if(trimOut!=null)trimOut.setText("OUT  "+time(end));
        if(selectionLabel!=null)selectionLabel.setText("Selected: "+time(len));
        if(clipLabel!=null)clipLabel.setText("Start    "+time(start)+"\nEnd      "+time(end)+"\nLength   "+time(len));
        if(waveformView!=null){waveformView.peaks=waveform;waveformView.duration=duration;waveformView.start=start;waveformView.end=end;waveformView.position=Math.max(0,Math.min(duration,waveformView.position));waveformView.invalidate();}
        if(meter!=null)meter.invalidate();
        if(input!=null)getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        refreshZoom();scheduleSessionSave();
    }
    void report(String msg){handler.post(()->status.setText(msg));}
    void licenses(String path){
        try {
            String[] children=getAssets().list(path);
            if(children!=null&&children.length>0){
                new android.app.AlertDialog.Builder(this).setTitle("Open source licenses")
                    .setItems(children,(d,index)->licenses(path+"/"+children[index])).setNegativeButton("Close",null).show();
            } else {
                String text;
                try(InputStream in=getAssets().open(path);ByteArrayOutputStream out=new ByteArrayOutputStream()){
                    copy(in,out);text=out.toString("UTF-8");
                }
                ScrollView scroll=new ScrollView(this);TextView view=label(text,13,Color.WHITE);view.setTextIsSelectable(true);scroll.addView(view);
                new android.app.AlertDialog.Builder(this).setTitle(path.substring(path.lastIndexOf('/')+1)).setView(scroll).setPositiveButton("Close",null).show();
            }
        }catch(IOException ex){report("Cannot open license: "+ex.getMessage());}
    }
    void pick(){
        if(busy||urlDownload!=null)return;
        Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);i.setType("audio/*");startActivityForResult(i,PICK);
    }
    @Override protected void onActivityResult(int req,int result,Intent data){
        super.onActivityResult(req,result,data);
        if(result!=RESULT_OK||data==null||data.getData()==null){if(req==SAVE)pendingSource=null;return;}
        if(req==PICK)openSource(data.getData());
        if(req==SAVE)export(data.getData());
        if(req==MobileTimeline.PICK)timeline.importAudio(data.getData());
        if(req==MobileTimeline.EXPORT)timeline.export(data.getData());
        if(req==MobileTimeline.SAVE_PROJECT)timeline.project(data.getData(),true);
        if(req==MobileTimeline.OPEN_PROJECT)timeline.project(data.getData(),false);
    }
    void load(Uri uri){
        if(busy)return;busy=true;stop();report("Loading audio...");
        final String displayName=displayName(uri);
        final File file;
        try{file=File.createTempFile("track_",".audio",SessionStore.directory(this));}
        catch(Exception e){busy=false;report("Cannot create editing copy: "+e.getMessage());return;}
        new Thread(()->{
            try {
                try(InputStream in=getContentResolver().openInputStream(uri);
                    FileOutputStream out=new FileOutputStream(file)){
                    if(in==null)throw new IOException("Cannot open file");
                    copy(in,out);out.getFD().sync();
                }
                MediaMetadataRetriever r=new MediaMetadataRetriever();String length;
                try{r.setDataSource(file.getAbsolutePath());length=r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION);}finally{r.release();}
                double seconds=length==null?0:Double.parseDouble(length)/1000.0;
                if(seconds<=0||!Double.isFinite(seconds))throw new IOException("Duration not available");
                float[] peaks=readWaveform(file,seconds);
                handler.post(()->{
                    if(isDestroyed()){file.delete();busy=false;return;}
                    File previous=input;name=displayName;
                    input=file;waveform=peaks;duration=seconds;start=0;end=seconds;fadeIn=0;fadeOut=0;gainDb=0;lastExportedEdit="";
                    inBar.setProgress(0);outBar.setProgress(1000);
                    fadeInBar.setProgress(0);fadeOutBar.setProgress(0);gainBar.setProgress(667);
                    normalize.setChecked(false);filename.setText(name);waveformView.fit();refresh();SessionStore.writeWave(this);
                    boolean saved=SessionStore.save(this);
                    if(saved&&previous!=null&&!previous.equals(file)){
                        try{if(SessionStore.owns(this,previous)){previous.delete();SessionStore.waveform(this,previous).delete();}}catch(IOException ignored){}
                    }
                    report(saved?"Loaded "+name:"Loaded; session autosave unavailable");busy=false;
                });
            }catch(Exception ex){file.delete();report("Load error: "+ex.getMessage());busy=false;}
        }).start();
    }
    String displayName(Uri uri){
        if("file".equals(uri.getScheme())&&uri.getPath()!=null)return new File(uri.getPath()).getName();
        try(Cursor cursor=getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){
            if(cursor!=null&&cursor.moveToFirst()){String title=cursor.getString(0);if(title!=null&&!title.trim().isEmpty())return title;}
        }catch(Exception ignored){}
        return "song";
    }
    String quote(String s){return "'"+s.replace("'","'\\''")+"'";}
    String filters(){
        StringBuilder f=new StringBuilder("asetpts=PTS-STARTPTS");
        if(normalize.isChecked())f.append(",loudnorm=I=-16:TP=-3:LRA=11");
        if(Math.abs(gainDb)>0.001)f.append(String.format(Locale.US,",volume=%+.2fdB",gainDb));
        if(fadeIn>0)f.append(String.format(Locale.US,",afade=t=in:st=0:d=%.3f",fadeIn));
        if(fadeOut>0)f.append(String.format(Locale.US,",afade=t=out:st=%.3f:d=%.3f",end-start-fadeOut,fadeOut));
        return f.append(",alimiter=limit=0.95:attack=5:release=50:level=0").toString();
    }
    String command(File output,boolean edited){
        StringBuilder b=new StringBuilder(String.format(Locale.US,"-y -nostdin -hide_banner -loglevel error -ss %.5f ",start));
        b.append("-i ").append(quote(input.getAbsolutePath()));
        b.append(String.format(Locale.US," -t %.5f -map 0:a:0 -vn -map_metadata -1 ",end-start));
        if(edited)b.append("-af ").append(quote(filters())).append(' ');
        return b.append("-codec:a libmp3lame -b:a 256k -ar 44100 -ac 2 -f mp3 ").append(quote(output.getAbsolutePath())).toString();
    }
    String[] editArguments(File output,boolean edited){java.util.ArrayList<String> args=new java.util.ArrayList<>(java.util.Arrays.asList("-y","-nostdin","-v","error","-threads","1","-ss",Double.toString(start),"-i",input.toString(),"-t",Double.toString(end-start),"-map","0:a:0","-vn","-map_metadata","-1"));if(edited){args.add("-af");args.add(filters());}java.util.Collections.addAll(args,"-c:a","libmp3lame","-b:a","256k","-ar","44100","-ac","2","-f","mp3",output.toString());return args.toArray(new String[0]);}
    void preview(boolean edited){
        if(input==null||busy)return;
        if(end-start<.05){report("Choose a longer clip");return;}
        double requested=waveformView.position;
        stop();playbackStart=start;playbackEnd=end;pendingSeek=Math.max(start,Math.min(end-.001,requested));busy=true;report("Preparing preview...");
        int generation=previewGeneration;
        File dest=new File(getCacheDir(),"mp3_lab_preview.mp3");
        FFmpegKit.executeAsync(command(dest,edited),session->{
            if(!ReturnCode.isSuccess(session.getReturnCode())){
                report("Preview encoding failed");busy=false;return;
            }
            handler.post(()->{
                if(generation!=previewGeneration||isDestroyed()||!foreground){busy=false;return;}
                try{
                    if(!focusPreview())throw new IOException("Phone audio is in use. Try preview again.");
                    player=new MediaPlayer();player.setDataSource(dest.getAbsolutePath());
                    player.prepare();player.setOnCompletionListener(mp->{stop();report("Preview finished");});
                    player.seekTo((long)((pendingSeek-playbackStart)*1000),MediaPlayer.SEEK_CLOSEST);
                    player.start();report(edited?"Playing edited preview":"Playing original clip");
                }catch(Exception e){report(e.getMessage());}finally{busy=false;}
            });
        });
    }
    void seekPlayback(double seconds){
        double lo=player!=null||busy?playbackStart:start,hi=player!=null||busy?playbackEnd:end;
        double target=Math.max(lo,Math.min(Math.max(lo,hi-.001),seconds));pendingSeek=target;
        if(player!=null)try{player.seekTo((long)((target-playbackStart)*1000),MediaPlayer.SEEK_CLOSEST);}catch(IllegalStateException e){report("Seek failed: "+e.getMessage());return;}
        waveformView.position=target;waveformView.invalidate();clock.setText(time(target)+" / "+time(duration));
        if(target!=seconds)report("Preview seeks within the selected clip. Move IN/OUT to include more audio.");
    }
    void stop(){
        previewGeneration++;
        if(timeline!=null)timeline.stop();
        if(player!=null){try{player.stop();}catch(Exception ignored){}player.release();player=null;}
        releasePreviewFocus();
    }
    void save(){
        if(input==null||busy)return;
        if(end-start<.05){report("Choose a longer clip");return;}
        Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);i.setType("audio/mpeg");
        i.putExtra(Intent.EXTRA_TITLE,name.replaceFirst("(?i)\\.[^.]+$","")+"_clip.mp3");
        startActivityForResult(i,SAVE);
    }
    void export(Uri uri){
        if(input==null||busy)return;
        final String exported=editSignature();
        busy=true;report("Exporting MP3 at 256 kbps...");
        File temp=new File(getCacheDir(),"mp3_lab_export.mp3");
        FFmpegKit.executeAsync(command(temp,true),session->{
            if(!ReturnCode.isSuccess(session.getReturnCode())){report("Encoding failed");busy=false;return;}
            new Thread(()->{
                try{
                    try(InputStream in=new FileInputStream(temp);OutputStream out=getContentResolver().openOutputStream(uri,"wt")){
                        if(out==null)throw new IOException("Output not writable");copy(in,out);out.flush();
                    }
                    MediaMetadataRetriever check=new MediaMetadataRetriever();
                    try{check.setDataSource(this,uri);String length=check.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION);
                        if(length==null||Long.parseLong(length)<=0)throw new IOException("Saved file has no playable audio");
                    }finally{check.release();}
                    handler.post(()->{if(!isDestroyed()){lastExportedEdit=exported;SessionStore.save(this);}});report("Saved and verified 256 kbps MP3");
                }catch(Exception e){report("Save failed: "+e.getMessage());}
                finally{busy=false;temp.delete();handler.post(()->{if(!isDestroyed()&&exported.equals(lastExportedEdit)&&pendingSource!=null){Uri next=pendingSource;pendingSource=null;openSource(next);}});}
            }).start();
        });
    }
    static void copy(InputStream in,OutputStream out)throws IOException{
        byte[] data=new byte[65536];int n;
        while((n=in.read(data))!=-1)out.write(data,0,n);
    }
    float[] readWaveform(File file,double seconds)throws IOException{WaveReader.Data data=WaveReader.read(file,seconds,getCacheDir());peakDb=data.peakDb();return data.peaks();}
    void rebuildRestoredWaveform(File source){
        busy=true;report("Session restored. Reading waveform…");
        new Thread(()->{try{float[] restored=readWaveform(source,duration);handler.post(()->{
            if(!isDestroyed()&&source.equals(input)){waveform=restored;SessionStore.writeWave(this);refresh();report("Editing session restored.");}busy=false;
        });}catch(Exception e){busy=false;report("Session restored; waveform unavailable: "+e.getMessage());}}).start();
    }
    @Override protected void onSaveInstanceState(Bundle state){
        handler.removeCallbacks(checkpoint);SessionStore.save(this);
        try{org.json.JSONObject saved=SessionStore.snapshot(this);if(saved!=null)state.putString("editingSession",saved.toString());}catch(Exception ignored){}
        super.onSaveInstanceState(state);
    }
    @Override protected void onDestroy(){handler.removeCallbacks(checkpoint);handler.removeCallbacks(openCompletedDownload);if(urlDownload!=null)urlDownload.cancel();if(timeline!=null)timeline.close();stop();super.onDestroy();}
    @Override protected void onResume(){super.onResume();foreground=true;String next=getSharedPreferences("settings",MODE_PRIVATE).getString("theme","classic");if(!next.equals(themeId)){String snapshot=null;try{org.json.JSONObject saved=SessionStore.snapshot(this);if(saved!=null)snapshot=saved.toString();}catch(Exception ignored){}themeId=next;Retro.configure(this);RetroLayout.create(this);if(snapshot!=null)SessionStore.restore(this,snapshot);}handler.post(playbackTick);handler.post(openCompletedDownload);}
    @Override protected void onPause(){foreground=false;handler.removeCallbacks(playbackTick);handler.removeCallbacks(checkpoint);handler.removeCallbacks(openCompletedDownload);SessionStore.save(this);stop();super.onPause();}
}
