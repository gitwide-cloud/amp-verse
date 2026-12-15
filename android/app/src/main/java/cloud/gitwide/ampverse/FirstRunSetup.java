package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.text.InputType;
import android.widget.*;
import java.util.*;
import java.util.concurrent.*;

/**
 * First-run setup (wish list 4), also under Settings › Music and downloads:
 * 1. Name this phone on the first run.
 * 2. Where is your music? (AMP Verse server on the network, music on this phone, or both)
 * 3. Where should offline playlist downloads go? (phone or SD card / USB,
 *    optional space limit, pick playlists to keep offline now or later)
 * These answers can be changed later. Nothing is downloaded or deleted here.
 */
final class FirstRunSetup {
    interface Actions {
        void chooseServer();
        void pickPhoneFolder();
        void openOffline();
    }
    static final long[] LIMITS={0,2L<<30,5L<<30,10L<<30,25L<<30,50L<<30};
    static final String[] LIMIT_LABELS={"No limit","2 GB","5 GB","10 GB","25 GB","50 GB"};

    static boolean needed(Context c){return !underTest()&&!c.getSharedPreferences(OfflineStorage.PREFS,0).getBoolean("done",false);}
    /** Device tests drive the main screens directly; never cover them with first-run questions. */
    private static boolean underTest(){try{Class.forName("androidx.test.platform.app.InstrumentationRegistry");return true;}catch(ClassNotFoundException absent){return false;}}
    private static void done(Context c){c.getSharedPreferences(OfflineStorage.PREFS,0).edit().putBoolean("done",true).apply();}
    private static int dp(Context c,int n){return (int)(n*c.getResources().getDisplayMetrics().density);}

    static void show(Activity a,Actions actions,boolean firstRun){
        if (firstRun) {
            namePhone(a, () -> showSources(a, actions, true));
        } else {
            showSources(a, actions, false);
        }
    }

    private static void namePhone(Activity activity, Runnable next) {
        LinearLayout page = new LinearLayout(activity);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(dp(activity, 20), dp(activity, 8), dp(activity, 20), 0);

        EditText name = new EditText(activity);
        name.setSingleLine(true);
        name.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        name.setHint("Device name");
        name.setSelectAllOnFocus(true);
        name.setText(DeviceKey.name(activity));
        page.addView(name);

        AlertDialog dialog = new AlertDialog.Builder(activity)
            .setTitle("Name this phone")
            .setView(page)
            .setPositiveButton("Next", null)
            .setNegativeButton("Use suggested name", (d, n) -> next.run())
            .setCancelable(false)
            .create();
        dialog.setOnShowListener(d -> dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            try {
                DeviceKey.rename(activity, name.getText().toString());
                dialog.dismiss();
                next.run();
            } catch (java.io.IOException error) {
                name.setError(error.getMessage());
            }
        }));
        dialog.show();
    }

    private static void showSources(Activity a,Actions actions,boolean firstRun){
        Appearance colors=new Appearance(a);
        LinearLayout page=new LinearLayout(a);page.setOrientation(LinearLayout.VERTICAL);page.setPadding(dp(a,20),dp(a,8),dp(a,20),0);
        TextView intro=new TextView(a);intro.setTextColor(colors.text);intro.setText("Choose one or both. You can change this later in Settings › Music and downloads.");page.addView(intro);
        CheckBox server=new CheckBox(a);server.setText("My AMP Verse server on the network");server.setTag("setup-source-server");server.setTextColor(colors.text);server.setChecked(true);page.addView(server);
        TextView found=new TextView(a);found.setTextColor(colors.muted);found.setPadding(dp(a,32),0,0,dp(a,8));found.setText("Looking for servers…");page.addView(found);
        CheckBox phone=new CheckBox(a);phone.setText("Music on this phone");phone.setTag("setup-source-phone");phone.setTextColor(colors.text);page.addView(phone);
        TextView phoneHint=new TextView(a);phoneHint.setTextColor(colors.muted);phoneHint.setPadding(dp(a,32),0,0,0);phoneHint.setText("You'll pick a folder. AMP Verse only reads it; your files stay where they are.");page.addView(phoneHint);
        ExecutorService worker=Executors.newSingleThreadExecutor();
        worker.execute(()->{
            String text;
            try{
                List<LibraryDiscovery.Host> hosts=LibraryDiscovery.find();
                if(hosts.isEmpty())text="None found yet. Make sure the server is on and this phone is on the same Wi-Fi, or type its address on the next step.";
                else{StringBuilder b=new StringBuilder("Found: ");for(int i=0;i<hosts.size();i++){if(i>0)b.append(", ");b.append(hosts.get(i).name);int songs=hosts.get(i).observation.optInt("track_count",-1);if(songs>=0)b.append(" · ").append(String.format(Locale.US,"%,d songs",songs));}text=b.toString();}
            }catch(Exception error){text="Couldn't search the network: "+error.getMessage();}
            String result=text;a.runOnUiThread(()->found.setText(result));
            worker.shutdown();
        });
        AlertDialog dialog=new AlertDialog.Builder(a).setTitle("Where is your music?").setView(page)
            .setPositiveButton("Next",(d,n)->storage(a,actions,server.isChecked(),phone.isChecked(),firstRun))
            .setNegativeButton(firstRun?"Skip for now":"Cancel",(d,n)->{if(firstRun)done(a);})
            .setCancelable(!firstRun).create();
        dialog.setOnDismissListener(d->worker.shutdownNow());
        dialog.show();
    }

    private static void storage(Activity a,Actions actions,boolean server,boolean phone,boolean firstRun){
        Appearance colors=new Appearance(a);
        LinearLayout page=new LinearLayout(a);page.setOrientation(LinearLayout.VERTICAL);page.setPadding(dp(a,20),dp(a,8),dp(a,20),0);
        TextView intro=new TextView(a);intro.setTextColor(colors.text);intro.setText("Offline playlists are saved in AMP Verse's own folder on the storage you pick. Syncing only ever removes songs from that folder, never from your own music.");page.addView(intro);
        RadioGroup where=new RadioGroup(a);List<OfflineStorage.Volume> volumes=OfflineStorage.volumes(a);OfflineStorage.Volume current=OfflineStorage.selected(a);
        for(OfflineStorage.Volume v:volumes){RadioButton r=new RadioButton(a);r.setId(android.view.View.generateViewId());r.setTag(v.id);r.setTextColor(colors.text);r.setText(v.label+" · "+OfflineStorage.size(v.free())+" free");where.addView(r);if(v.id.equals(current.id))r.setChecked(true);}
        page.addView(where);
        if(volumes.size()==1){TextView none=new TextView(a);none.setTextColor(colors.muted);none.setText("No SD card or USB drive found. Insert one and reopen this to use it.");page.addView(none);}
        TextView limitLabel=new TextView(a);limitLabel.setTextColor(colors.text);limitLabel.setPadding(0,dp(a,12),0,0);limitLabel.setText("Space downloads may use");page.addView(limitLabel);
        Spinner limit=new Spinner(a);limit.setAdapter(new ArrayAdapter<>(a,android.R.layout.simple_spinner_dropdown_item,LIMIT_LABELS));
        long saved=OfflineStorage.limit(a);for(int i=0;i<LIMITS.length;i++)if(LIMITS[i]==saved)limit.setSelection(i);page.addView(limit);
        TextView used=new TextView(a);used.setTextColor(colors.muted);used.setText("Downloads use "+OfflineStorage.size(OfflineStorage.used(a))+" now. You'll get a warning before the limit is reached.");page.addView(used);
        CheckBox now=new CheckBox(a);now.setText("Choose playlists to keep offline now");now.setTag("setup-offline-now");now.setTextColor(colors.text);now.setChecked(firstRun&&server);page.addView(now);
        new AlertDialog.Builder(a).setTitle("Where should downloads go?").setView(page)
            .setPositiveButton(firstRun?"Finish":"Save",(d,n)->{
                OfflineStorage.setLimit(a,LIMITS[Math.max(0,limit.getSelectedItemPosition())]);
                int checked=where.getCheckedRadioButtonId();String volume=checked==-1?current.id:(String)where.findViewById(checked).getTag();
                boolean offline=now.isChecked();
                Runnable next=()->{done(a);if(server)actions.chooseServer();if(phone)actions.pickPhoneFolder();if(offline)actions.openOffline();};
                if(volume.equals(current.id)){next.run();return;}
                if(OfflineStorage.used(a)==0){change(a,volume,false,next);return;}
                new AlertDialog.Builder(a).setTitle("Move downloads?")
                    .setMessage("You already have "+OfflineStorage.size(OfflineStorage.used(a))+" of offline playlists. Move them to the new storage?")
                    .setPositiveButton("Move them",(x,y)->change(a,volume,true,next))
                    .setNegativeButton("Leave them",(x,y)->change(a,volume,false,next)).show();
            })
            .setNegativeButton("Back",(d,n)->showSources(a,actions,firstRun)).setCancelable(false).show();
    }

    private static void change(Activity a,String volume,boolean move,Runnable next){
        if(move&&PlaybackService.mixerSettingsBusy()){Toast.makeText(a,"Stop playback first, then move downloads in Settings › Music and downloads.",Toast.LENGTH_LONG).show();next.run();return;}
        ProgressDialogLike progress=new ProgressDialogLike(a,move?"Moving downloads…":"Saving…");
        ExecutorService worker=Executors.newSingleThreadExecutor();
        worker.execute(()->{
            String error=null;
            try{OfflineStorage.change(a,volume,move);}catch(Exception e){error=e.getMessage();}
            String failure=error;
            a.runOnUiThread(()->{progress.dismiss();if(failure!=null)Toast.makeText(a,"Downloads were not moved: "+failure,Toast.LENGTH_LONG).show();else if(move)Toast.makeText(a,"Downloads moved",Toast.LENGTH_SHORT).show();next.run();});
            worker.shutdown();
        });
    }

    /** Minimal non-cancelable busy dialog (ProgressDialog is deprecated). */
    private static final class ProgressDialogLike {
        private final AlertDialog dialog;
        ProgressDialogLike(Activity a,String text){ProgressBar bar=new ProgressBar(a);bar.setIndeterminate(true);dialog=new AlertDialog.Builder(a).setTitle(text).setView(bar).setCancelable(false).show();}
        void dismiss(){if(dialog.isShowing())dialog.dismiss();}
    }
}
