package cloud.gitwide.ampverse;
import android.app.*;
import android.content.*;
import android.content.pm.PackageInfo;
import android.net.Uri;
import android.os.Build;
import android.widget.*;
import org.json.*;

/** Add-on cards show installation and update status directly. */
final class ModuleManager extends LinearLayout {
    final Activity a;final Appearance colors;final LinearLayout rows;
    final TextView status;final Button[] tabs=new Button[2];
    JSONObject catalog;int tab;boolean fetching;
    private final Modules.UpdateActions updates;
    private final java.util.Set<String> expanded=new java.util.HashSet<>();
    ModuleManager(Activity a){this(a,true);}
    ModuleManager(Activity a,boolean loadCatalog){this(a,loadCatalog,new Modules.UpdateActions(){public void core(){AppUpdate.start(a);}public void module(String id){Modules.download(a,id);}});}
    ModuleManager(Activity a,boolean loadCatalog,Modules.UpdateActions updates){super(a);this.a=a;this.updates=updates;colors=new Appearance(a);setOrientation(VERTICAL);setPadding(dp(10),dp(8),dp(10),dp(8));setBackground(Chrome.panel(colors,false));
        addView(label("AMP Verse "+BuildConfig.EDITION+" · "+BuildConfig.VERSION_NAME,17));LinearLayout nav=new LinearLayout(a);String[] names={"All add-ons","Updates"};for(int i=0;i<2;i++){final int n=i;tabs[i]=button(names[i],()->{tab=n;draw();});nav.addView(tabs[i],new LayoutParams(0,dp(50),1));}addView(nav);
        status=label("Checking official GitHub packages…",13);addView(status);rows=new LinearLayout(a);rows.setOrientation(VERTICAL);addView(button("Lab add-ons",()->DownloadAddons.open(a)));addView(rows);draw();if(loadCatalog)fetch();
    }
    int dp(int n){return (int)(n*getResources().getDisplayMetrics().density);}
    TextView label(String title,int size){TextView v=new TextView(a);v.setText(title);v.setTextColor(colors.text);v.setTextSize(size);v.setPadding(dp(4),dp(5),dp(4),dp(5));return v;}
    Button button(String title,Runnable action){Button b=new Button(a);b.setText(title);b.setAllCaps(false);b.setTextColor(colors.text);b.setMinHeight(dp(48));b.setBackground(Chrome.button(colors,false));b.setOnClickListener(v->action.run());return b;}
    static String description(String id){return switch(id){case "core"->"Music playback, Library and the AMP Verse module launcher.";case "dj"->"Two-deck mixing, prepared playlists, Cue Decks and sampler.";case "lab"->"Local audio editing, trim, fades, gain, normalize and MP3 export.";case "cast"->"Find stations, listen, save playlists with cues and use Google Cast.";case "downloader"->"Download supported audio links and send saved songs to your Library.";case "remote"->"Discover and control your desktop Player or DJ.";default->"Browse public podcasts and RSS feeds; preview, subscribe and save episodes.";};}
    void fetch(){if(fetching)return;fetching=true;new Thread(()->{try{JSONObject result=new ModuleDownloads().catalog();if(result.getInt("schema")!=1)throw new IllegalStateException("Unsupported module catalog");a.runOnUiThread(()->{fetching=false;catalog=result;status.setText("Official GitHub catalog · "+result.optString("version"));draw();});}catch(Exception error){a.runOnUiThread(()->{fetching=false;status.setText(error.getMessage()+". Installed modules still work offline.");draw();});}},"AMP module catalog").start();}
    String incompatibility(JSONObject entry){if(entry==null)return "No downloadable package is published in this catalog.";if(entry.optInt("api")!=1||entry.optInt("min_core",Integer.MAX_VALUE)>BuildConfig.VERSION_CODE)return "Update AMP Verse before installing this module.";if(entry.optInt("min_sdk",Integer.MAX_VALUE)>Build.VERSION.SDK_INT)return "This package needs a newer Android version.";return "";}
    ModuleInstallState state(JSONObject entry,PackageInfo installed,boolean included){return ModuleInstallState.resolve(included,BuildConfig.VERSION_CODE,installed==null?-1:installed.getLongVersionCode(),entry==null?0:entry.optLong("version_code"),incompatibility(entry).isEmpty());}
    TextView badge(String id,ModuleInstallState state){
        boolean light=colors.background==0xfff1f3f9;
        int ink=state==ModuleInstallState.INSTALLED?(light?0xff176b35:0xff82e6a6):state==ModuleInstallState.UPDATE_AVAILABLE?(light?0xff765700:0xffffd229):(light?0xff765700:0xffffd229);
        int fill=state==ModuleInstallState.INSTALLED?(light?0xffe6f4e9:0xff163724):state==ModuleInstallState.UPDATE_AVAILABLE?(light?0xfffff3c4:0xff493e10):(light?0xfffff3c4:0xff493e10);
        TextView badge=label(state.label,14);badge.setTextColor(ink);badge.setPadding(dp(8),dp(4),dp(8),dp(4));badge.setTag("addon-status-"+id);badge.setContentDescription(Modules.label(id)+": "+state.label);
        android.graphics.drawable.GradientDrawable background=new android.graphics.drawable.GradientDrawable();background.setColor(fill);background.setStroke(dp(1),ink);background.setCornerRadius(dp(12));badge.setBackground(background);
        android.graphics.drawable.GradientDrawable dot=new android.graphics.drawable.GradientDrawable();dot.setShape(android.graphics.drawable.GradientDrawable.OVAL);dot.setColor(ink);dot.setBounds(0,0,dp(10),dp(10));badge.setCompoundDrawables(dot,null,null,null);badge.setCompoundDrawablePadding(dp(6));return badge;
    }
    void addCard(String id,JSONObject entry,PackageInfo installed,boolean included){
        ModuleInstallState current=state(entry,installed,included);
        LinearLayout card=new LinearLayout(a);card.setOrientation(VERTICAL);card.setPadding(dp(8),dp(8),dp(8),dp(8));card.setBackground(Chrome.panel(colors,false));card.setTag("addon-card-"+id);LayoutParams spacing=new LayoutParams(-1,-2);spacing.bottomMargin=dp(8);rows.addView(card,spacing);
        boolean stacked=getResources().getConfiguration().fontScale>1.2f||getResources().getConfiguration().screenWidthDp<360;
        LinearLayout heading=new LinearLayout(a);heading.setOrientation(stacked?VERTICAL:HORIZONTAL);heading.setGravity(android.view.Gravity.CENTER_VERTICAL);
        TextView title=label(Modules.label(id),16);title.setTextSize(16);heading.addView(title,new LayoutParams(stacked?-1:0,-2,stacked?0:1));TextView statusBadge=badge(id,current);heading.addView(statusBadge,new LayoutParams(-2,-2));card.addView(heading);
        if(included)card.addView(label((id.equals("core")?"Installed "+BuildConfig.EDITION:"Included in Full")+" · "+BuildConfig.VERSION_NAME,14));
        if(installed!=null)card.addView(label("Separate app · "+installed.versionName+(a.getSharedPreferences("modules",0).getBoolean("enabled-"+id,true)?"":" · Disabled"),14));
        card.addView(label(description(id),14));
        boolean needsCore=included&&entry!=null&&entry.optLong("version_code")>BuildConfig.VERSION_CODE;
        boolean companionUpdate=installed!=null&&entry!=null&&entry.optLong("version_code")>installed.getLongVersionCode()&&!needsCore;
        String target=needsCore?"core":id;
        Runnable action=needsCore?updates::core:companionUpdate?()->updates.module(id):included?()->a.startActivity(new Intent().setClassName(Modules.BASE,Modules.BASE+".MainActivity").addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra("module",id.equals("core")?"AMP Player":Modules.label(id))):current==ModuleInstallState.INSTALLED?()->Modules.open(a,id):()->updates.module(id);
        Runnable toggle=()->{if(!expanded.add(id))expanded.remove(id);draw();};
        Runnable confirm=()->confirmUpdate(id,entry,installed,included,action);
        statusBadge.setOnClickListener(v->{if(current==ModuleInstallState.UPDATE_AVAILABLE)confirm.run();else toggle.run();});
        statusBadge.setFocusable(true);statusBadge.setMinHeight(dp(48));
        statusBadge.setAccessibilityDelegate(new android.view.View.AccessibilityDelegate(){@Override public void onInitializeAccessibilityNodeInfo(android.view.View view,android.view.accessibility.AccessibilityNodeInfo info){super.onInitializeAccessibilityNodeInfo(view,info);info.setClassName(Button.class.getName());}});
        card.setOnClickListener(v->{if(current==ModuleInstallState.UPDATE_AVAILABLE)action.run();else toggle.run();});
        title.setOnClickListener(v->card.performClick());
        String titleAction=needsCore?"Update AMP Verse":current==ModuleInstallState.INSTALLED?"Open":current==ModuleInstallState.UPDATE_AVAILABLE?"Update":"Install";
        if(current==ModuleInstallState.AVAILABLE&&!incompatibility(entry).isEmpty()&&!Modules.cached(a,id))card.addView(label(catalog==null?"Connect to check downloads.":incompatibility(entry),14));
        else addAction(card,id,target,titleAction,current==ModuleInstallState.UPDATE_AVAILABLE?confirm:action);
        if(expanded.contains(id))inlineDetails(card,id,entry,installed,included);

    }
    private void confirmUpdate(String id,JSONObject entry,PackageInfo installed,boolean included,Runnable update){
        if(entry==null){Toast.makeText(a,"Refresh the catalog to load release details.",Toast.LENGTH_LONG).show();return;}
        if(included&&entry.optLong("version_code")>BuildConfig.VERSION_CODE&&catalog!=null){JSONObject editions=catalog.optJSONObject("editions"),core=editions==null?null:editions.optJSONObject(BuildConfig.EDITION);if(core!=null)entry=core;}
        String old=included?BuildConfig.VERSION_NAME:installed==null?"Not installed":installed.versionName;
        String text=old+" → "+entry.optString("version","Published update")+"\n\nDownload: "+String.format(java.util.Locale.ROOT,"%.1f MB",entry.optLong("size")/1048576.)+"\n\n"+entry.optString("release_notes","No release notes published.");
        new AlertDialog.Builder(a).setTitle("Update "+Modules.label(id)).setMessage(text).setPositiveButton("Update now",(d,n)->update.run()).setNegativeButton("Cancel",null).show();
    }
    private void updateAll(){
        try{
            JSONArray targets=new JSONArray();boolean core=false;JSONObject entries=catalog==null?null:catalog.optJSONObject("android");
            JSONObject app=coreEntry();if(app!=null&&app.optLong("version_code")>BuildConfig.VERSION_CODE){targets.put(new JSONObject().put("id","core").put("version_code",app.getLong("version_code")));core=true;}
            for(String id:Modules.IDS){JSONObject entry=entries==null?null:entries.optJSONObject(id);PackageInfo installed=null;try{installed=Modules.installed(a,id);}catch(Exception ignored){}
                boolean included=Modules.embedded(id);if(state(entry,installed,included)!=ModuleInstallState.UPDATE_AVAILABLE)continue;
                if(included&&entry.optLong("version_code")>BuildConfig.VERSION_CODE){if(!core){targets.put(new JSONObject().put("id","core").put("version_code",entry.getLong("version_code")));core=true;}if(installed!=null&&entry.optLong("version_code")>installed.getLongVersionCode())targets.put(new JSONObject().put("id",id).put("version_code",entry.getLong("version_code")));}
                else targets.put(new JSONObject().put("id",id).put("version_code",entry.getLong("version_code")));
            }
            Modules.queueUpdates(a,targets,updates);status.setText("Updates queued. Android asks you to approve each installation.");
        }catch(Exception error){status.setText("Updates could not start: "+error.getMessage());}
    }
    private JSONObject coreEntry(){JSONObject editions=catalog==null?null:catalog.optJSONObject("editions");return editions==null?null:editions.optJSONObject(BuildConfig.EDITION);}
    private void inlineDetails(LinearLayout card,String id,JSONObject entry,PackageInfo installed,boolean included){
        PackageInfo info=installed;try{if(included)info=a.getPackageManager().getPackageInfo(a.getPackageName(),android.content.pm.PackageManager.GET_PERMISSIONS);else if(info!=null)info=a.getPackageManager().getPackageInfo(info.packageName,android.content.pm.PackageManager.GET_PERMISSIONS);}catch(Exception ignored){}
        card.addView(label("Version: "+(included?BuildConfig.VERSION_NAME:info==null?"Not installed":info.versionName)+"\nPublisher: AMP Verse contributors",14));
        card.addView(label(description(id),14));
        if(info!=null){card.addView(label("Installed at: "+(info.applicationInfo==null?"Not recorded":info.applicationInfo.sourceDir)+"\nLast updated: "+(info.lastUpdateTime<=0?"Not recorded":java.text.DateFormat.getDateTimeInstance().format(new java.util.Date(info.lastUpdateTime))),13));card.addView(label("Permissions: "+(info.requestedPermissions==null?"None declared":String.join(", ",info.requestedPermissions)),13));}
        if(included||installed!=null)card.addView(button("Open",()->{if(included)a.startActivity(new Intent().setClassName(Modules.BASE,Modules.BASE+".MainActivity").addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra("module",id.equals("core")?"AMP Player":Modules.label(id)));else Modules.open(a,id);}));
        card.addView(button("Check for updates",this::fetch));
        card.addView(button("Release notes",()->a.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(AppUpdate.GITHUB+"/releases")))));
        if(!included&&installed!=null){card.addView(button(a.getSharedPreferences("modules",0).getBoolean("enabled-"+id,true)?"Disable":"Enable",()->{SharedPreferences prefs=a.getSharedPreferences("modules",0);prefs.edit().putBoolean("enabled-"+id,!prefs.getBoolean("enabled-"+id,true)).apply();draw();}));card.addView(button("Uninstall",()->a.startActivity(new Intent(Intent.ACTION_DELETE,Uri.parse("package:"+Modules.BASE+"."+id)))));}
        else if(included)card.addView(label("Included in AMP Verse; it updates with the app and cannot be uninstalled separately.",13));
    }
    void draw(){rows.removeAllViews();for(int i=0;i<2;i++){tabs[i].setBackground(Chrome.button(colors,tab==i));tabs[i].setTextColor(Chrome.ink(colors,tab==i));}
        int waiting=coreEntry()!=null&&coreEntry().optLong("version_code")>BuildConfig.VERSION_CODE?1:0;JSONObject releases=catalog==null?null:catalog.optJSONObject("android");
        for(String id:Modules.IDS){PackageInfo installed=null;try{installed=Modules.installed(a,id);}catch(Exception ignored){}if(state(releases==null?null:releases.optJSONObject(id),installed,Modules.embedded(id))==ModuleInstallState.UPDATE_AVAILABLE)waiting++;}
        if(waiting>1){Button all=button("Update all",this::updateAll);all.setTag("addon-update-all");rows.addView(all);}
        if(!a.getSharedPreferences("modules",0).getString("update-all","[]").equals("[]"))rows.addView(button("Resume queued updates",()->{try{Modules.retryQueuedUpdates(a,updates);}catch(Exception error){status.setText(error.getMessage());}}));
        addCard("core",coreEntry(),null,true);
        int count=0;for(String id:Modules.IDS){PackageInfo installed=null;try{installed=Modules.installed(a,id);}catch(Exception ignored){}boolean included=Modules.embedded(id);JSONObject entries=catalog==null?null:catalog.optJSONObject("android"),entry=entries==null?null:entries.optJSONObject(id);
            if(tab==1&&state(entry,installed,included)!=ModuleInstallState.UPDATE_AVAILABLE)continue;count++;addCard(id,entry,installed,included);
        }
        if(count==0)rows.addView(label(catalog==null?"Refresh the catalog to check for updates.":"No updates available.",15));
        rows.addView(button("Refresh GitHub catalog",this::fetch));
        rows.addView(button("GitHub releases & source",()->a.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(AppUpdate.GITHUB+"/releases")))));
    }
    private void addAction(LinearLayout card,String id,String target,String title,Runnable action){
        UpdateProgress.State state=UpdateProgress.get(target);boolean busy=state!=null&&state.busy;
        boolean cached=target.equals("core")?AppUpdate.hasDownload(a):Modules.cached(a,target);
        if(state!=null){card.addView(label(state.text,13));if(busy){ProgressBar progress=new ProgressBar(a,null,android.R.attr.progressBarStyleHorizontal);progress.setTag("addon-progress-"+id);progress.setMax(100);progress.setIndeterminate(state.percent<0);if(state.percent>=0)progress.setProgress(state.percent);card.addView(progress,new LayoutParams(-1,dp(8)));}}
        Button primary=button(busy?"Cancel download":cached?"Install":title,()->{if(busy){if(target.equals("core"))AppUpdate.cancel();else Modules.cancelDownload(target);}else if(cached){if(target.equals("core"))AppUpdate.start(a);else Modules.download(a,target);}else action.run();});primary.setTag("addon-action-"+id);card.addView(primary);
    }
    private final Runnable updateEvents=()->post(()->{if(isAttachedToWindow())draw();});
    private boolean observingPackages;
    private final BroadcastReceiver packageChanges=new BroadcastReceiver(){@Override public void onReceive(Context context,Intent intent){String pkg=intent.getData()==null?"":intent.getData().getSchemeSpecificPart();if(pkg!=null&&pkg.startsWith(Modules.BASE+".")){try{Modules.advanceUpdates(a,updates);}catch(Exception error){status.setText(error.getMessage());}draw();}}};
    @Override protected void onAttachedToWindow(){super.onAttachedToWindow();IntentFilter filter=new IntentFilter();filter.addAction(Intent.ACTION_PACKAGE_ADDED);filter.addAction(Intent.ACTION_PACKAGE_REMOVED);filter.addAction(Intent.ACTION_PACKAGE_REPLACED);filter.addAction(Intent.ACTION_PACKAGE_CHANGED);filter.addDataScheme("package");filter.addDataSchemeSpecificPart(Modules.BASE+".",android.os.PatternMatcher.PATTERN_PREFIX);androidx.core.content.ContextCompat.registerReceiver(a,packageChanges,filter,androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED);observingPackages=true;UpdateProgress.listen(updateEvents);draw();}
    @Override protected void onDetachedFromWindow(){UpdateProgress.unlisten(updateEvents);if(observingPackages){a.unregisterReceiver(packageChanges);observingPackages=false;}super.onDetachedFromWindow();}
    void details(String id,JSONObject entry,PackageInfo installed,boolean included){String text=description(id)+"\n\n"+(included?"Bundled with Full; no companion is required.":"Signed companion. AMP Player owns playback and library access.");if(entry!=null)text+="\n\nVersion "+entry.optString("version")+"\nDownload "+String.format(java.util.Locale.ROOT,"%.1f MB",entry.optLong("size")/1048576.)+"\nMinimum core: "+entry.optInt("min_core")+"\n\n"+entry.optString("release_notes");String reason=incompatibility(entry);if(!reason.isEmpty()&&!included)text+="\n\n"+reason;
        AlertDialog.Builder dialog=new AlertDialog.Builder(a).setTitle(Modules.label(id)).setMessage(text).setNegativeButton("Close",null);
        if(included)dialog.setPositiveButton("Open",(d,w)->a.startActivity(new Intent().setClassName(Modules.BASE,Modules.BASE+".MainActivity").addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra("module",id.equals("core")?"AMP Player":Modules.label(id))));
        else if(installed!=null)dialog.setPositiveButton("Open",(d,w)->Modules.open(a,id));
        else if(reason.isEmpty())dialog.setPositiveButton("Install",(d,w)->Modules.download(a,id));
        if(installed!=null)dialog.setNeutralButton("Manage companion",(d,w)->new AlertDialog.Builder(a).setTitle(Modules.label(id)).setItems(new String[]{"Update from GitHub","Enable / disable","Uninstall companion"},(menu,n)->{if(n==0)Modules.download(a,id);else if(n==1){SharedPreferences prefs=a.getSharedPreferences("modules",0);boolean enabled=!prefs.getBoolean("enabled-"+id,true);prefs.edit().putBoolean("enabled-"+id,enabled).apply();Toast.makeText(a,enabled?"Enabled":"Disabled",Toast.LENGTH_SHORT).show();}else a.startActivity(new Intent(Intent.ACTION_DELETE,Uri.parse("package:"+Modules.BASE+"."+id)));}).setNegativeButton("Close",null).show());
        dialog.show();
    }
    static void show(Activity a){ScrollView scroll=new ScrollView(a);scroll.addView(new ModuleManager(a));new AlertDialog.Builder(a).setTitle("Add-ons and updates").setView(scroll).setPositiveButton("Done",null).show();}
}
