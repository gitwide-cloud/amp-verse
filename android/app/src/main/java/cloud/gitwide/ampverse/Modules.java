package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.os.*;
import android.widget.*;
import androidx.core.content.FileProvider;
import org.json.*;
import java.io.*;
import java.security.MessageDigest;
import java.util.*;

/** Signed Android applications, never downloaded code loaded into AMP Player. */
public final class Modules {
    interface UpdateActions {void core();void module(String id);}
    private static UpdateActions updateActions(Activity a){return new UpdateActions(){public void core(){AppUpdate.start(a);}public void module(String id){download(a,id);}};}
    /** One durable queue, advanced by package/foreground events, never a timer. */
    static synchronized void queueUpdates(Activity a,JSONArray targets,UpdateActions actions)throws Exception{
        if(targets.length()>IDS.length+1)throw new IOException("Too many queued updates");
        Set<String> ids=new HashSet<>();
        for(int i=0;i<targets.length();i++){JSONObject target=targets.getJSONObject(i);String id=target.getString("id");if((!id.equals("core")&&!Arrays.asList(IDS).contains(id))||!ids.add(id)||target.getLong("version_code")<=0)throw new IOException("Invalid queued update");target.put("started",false);}
        SharedPreferences prefs=a.getSharedPreferences("modules",0);
        // Repeated Update all clicks must not reset an installer already awaiting confirmation.
        if(new JSONArray(prefs.getString("update-all","[]")).length()>0){advanceUpdates(a,actions);return;}
        if(!prefs.edit().putString("update-all",targets.toString()).commit())throw new IOException("Could not save the update queue");
        advanceUpdates(a,actions);
    }
    static void resumeQueuedUpdates(Activity a){try{advanceUpdates(a,updateActions(a));}catch(Exception error){UpdateProgress.publish("core","Queued updates paused: "+error.getMessage(),-1,false);}}
    static synchronized void retryQueuedUpdates(Activity a,UpdateActions actions)throws Exception{
        SharedPreferences prefs=a.getSharedPreferences("modules",0);JSONArray queue=new JSONArray(prefs.getString("update-all","[]"));if(queue.length()==0)return;queue.getJSONObject(0).put("started",false);if(!prefs.edit().putString("update-all",queue.toString()).commit())throw new IOException("Could not resume updates");advanceUpdates(a,actions);
    }
    static synchronized void advanceUpdates(Activity a,UpdateActions actions)throws Exception{
        if(a.isFinishing()||a.isDestroyed())return;
        SharedPreferences prefs=a.getSharedPreferences("modules",0);JSONArray queue=new JSONArray(prefs.getString("update-all","[]"));boolean changed=false;
        while(queue.length()>0){JSONObject target=queue.getJSONObject(0);String id=target.getString("id");long installed=-1;if(id.equals("core"))installed=BuildConfig.VERSION_CODE;else if(Arrays.asList(IDS).contains(id)){try{installed=Modules.installed(a,id).getLongVersionCode();}catch(PackageManager.NameNotFoundException missing){}}else throw new IOException("Unknown queued add-on");
            if(installed<target.getLong("version_code"))break;queue.remove(0);changed=true;
        }
        if(changed&&!prefs.edit().putString("update-all",queue.toString()).commit())throw new IOException("Could not record the completed update");
        if(queue.length()==0||AppUpdate.busy||downloading.get())return;
        JSONObject next=queue.getJSONObject(0);if(next.optBoolean("started"))return;
        next.put("started",true);if(!prefs.edit().putString("update-all",queue.toString()).commit())throw new IOException("Could not start the queued update");
        String id=next.getString("id");if(id.equals("core"))actions.core();else actions.module(id);
    }
    private static final java.util.concurrent.atomic.AtomicBoolean downloading=new java.util.concurrent.atomic.AtomicBoolean();
    private static volatile ModuleDownloads activeDownload;
    private static volatile String activeId="";
    static void cancelDownload(String id){ModuleDownloads current=activeDownload;if(id.equals(activeId)&&current!=null)current.cancel();}
    static final String BASE="cloud.gitwide.ampverse";
    static final String[] IDS={"dj","lab","cast","podcasts","remote","downloader"};
    static String label(String id){return id.equals("core")?"AMP Verse":id.equals("dj")?"AMP DJ":id.equals("lab")?"AMP Lab":id.equals("cast")?"AMP Cast":id.equals("remote")?"AMP Remote":id.equals("downloader")?"AMP Downloader":"AMP Podcasts";}
    static String moduleId(String label){for(String id:IDS)if(label(id).equals(label))return id;return null;}
    static boolean embedded(String id){return !id.equals("downloader")&&BuildConfig.EDITION.equals("full")&&Arrays.asList(IDS).contains(id);}
    static PackageInfo installed(Context c,String id)throws Exception{
        if(!Arrays.asList(IDS).contains(id))throw new IOException("Unknown AMP module");
        PackageInfo info=c.getPackageManager().getPackageInfo(BASE+"."+id,PackageManager.GET_META_DATA|PackageManager.GET_SIGNING_CERTIFICATES);
        if(c.getPackageManager().checkSignatures(BASE,info.packageName)!=PackageManager.SIGNATURE_MATCH)throw new IOException("This module has a different signing identity");
        Bundle meta=info.applicationInfo.metaData;
        if(meta==null||meta.getInt("amp.api")!=1||!id.equals(meta.getString("amp.module"))||meta.getInt("amp.minCore")>BuildConfig.VERSION_CODE)throw new IOException("Update AMP Player and its module to compatible versions");
        return info;
    }
    public static void open(Activity a,String id){
        try{installed(a,id);if(!a.getSharedPreferences("modules",0).getBoolean("enabled-"+id,true))throw new IOException("This module is disabled in Add-ons");a.startActivity(new Intent().setClassName(BASE+"."+id,id.equals("downloader")?BASE+".downloader.DownloadActivity":BASE+".CompanionActivity"));}
        catch(Exception error){new AlertDialog.Builder(a).setTitle(label(id)).setMessage("Install or enable this signed companion in Add-ons. "+error.getMessage()).setPositiveButton("Add-ons",(d,w)->show(a)).setNegativeButton("Close",null).show();}
    }
    static void show(Activity a){ModuleManager.show(a);}
    static boolean cached(Context context,String id){
        try{String text=context.getSharedPreferences("modules",0).getString("cached-"+id,"");if(text.isEmpty())return false;
            JSONObject receipt=new JSONObject(text);long version=receipt.getLong("version_code");
            try{if(context.getPackageManager().getPackageInfo(BASE+"."+id,0).getLongVersionCode()>=version)return false;}catch(PackageManager.NameNotFoundException missing){}
            return new File(receipt.getString("path")).isFile();
        }catch(Exception invalid){return false;}
    }
    static void download(Activity activity,String id){
        if(!Arrays.asList(IDS).contains(id))return;
        if(AppUpdate.busy||!downloading.compareAndSet(false,true)){Toast.makeText(activity,"Another update is downloading",Toast.LENGTH_LONG).show();return;}
        if(!UpdateProgress.begin(id)){downloading.set(false);Toast.makeText(activity,"Another update is downloading",Toast.LENGTH_LONG).show();return;}
        Context app=activity.getApplicationContext();ModuleDownloads http=new ModuleDownloads();activeDownload=http;activeId=id;
        UpdateProgress.publish(id,"Checking download…",-1,true);
        new Thread(()->{File partial=null;boolean cachedAttempt=false;try{
            SharedPreferences prefs=app.getSharedPreferences("modules",0);String saved=prefs.getString("cached-"+id,"");JSONObject entry;
            File directory=new File(app.getFilesDir(),"updates");if(!directory.isDirectory()&&!directory.mkdirs())throw new IOException("Cannot create download folder");
            File complete;
            if(!saved.isEmpty()&&cached(app,id)){
                cachedAttempt=true;entry=new JSONObject(saved);complete=new File(entry.getString("path"));
                if(!CachedApk.verified(directory,complete,entry.getLong("size"),entry.getString("sha256")))throw new IOException("Saved download changed. Tap again to download a fresh copy.");
            }else{
                JSONObject manifest=http.catalog();if(manifest.getInt("schema")!=1)throw new IOException("Unsupported module catalog");
                entry=manifest.getJSONObject("android").getJSONObject(id);String pkg=entry.getString("package_id"),name=entry.getString("name"),hash=entry.getString("sha256");long size=entry.getLong("size");
                if(!pkg.equals(BASE+"."+id)||entry.getInt("api")!=1||entry.getInt("min_core")>BuildConfig.VERSION_CODE||entry.getInt("min_sdk")>Build.VERSION.SDK_INT||!entry.getJSONArray("abis").toString().contains("arm64-v8a"))throw new IOException("Update AMP Verse first; this add-on is not compatible");
                if(!name.matches("[A-Za-z0-9][A-Za-z0-9._-]{0,178}\\.apk")||name.contains("..")||!hash.matches("[a-fA-F0-9]{64}")||size<1||size>536870912)throw new IOException("Invalid add-on download information");
                partial=new File(directory,name+".part");MessageDigest digest=MessageDigest.getInstance("SHA-256");long count=0;
                try(InputStream in=http.open(entry.getString("url"));FileOutputStream out=new FileOutputStream(partial)){
                    byte[] buffer=new byte[65536];int n;while((n=in.read(buffer))!=-1){if(http.cancelled.get())throw new IOException("Download cancelled");count+=n;if(count>size)throw new IOException("Add-on size mismatch");out.write(buffer,0,n);digest.update(buffer,0,n);UpdateProgress.publish(id,"Downloading…",(int)(100*count/size),true);}out.getFD().sync();
                }
                if(count!=size||!AppUpdate.hex(digest.digest()).equalsIgnoreCase(hash))throw new IOException("Add-on checksum mismatch");
                validate(app,partial,pkg,entry.getLong("version_code"),entry.getString("signer_sha256"));
                if(http.cancelled.get())throw new IOException("Download cancelled");complete=new File(directory,name);java.nio.file.Files.move(partial.toPath(),complete.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                entry=new JSONObject(entry.toString()).put("path",complete.toString());
                if(!prefs.edit().putString("cached-"+id,entry.toString()).commit())throw new IOException("Could not save the verified download receipt");
            }
            validate(app,complete,entry.getString("package_id"),entry.getLong("version_code"),entry.getString("signer_sha256"));
            prefs.edit().putString("pending",complete.toString()).putString("pending-id",id).putString("package",entry.getString("package_id")).putLong("version",entry.getLong("version_code")).putString("signer",entry.getString("signer_sha256")).putBoolean("install_requested",true).remove("permission_prompted").apply();
            UpdateProgress.publish(id,"Ready to install",100,false);
            activity.runOnUiThread(()->installPending(activity));
        }catch(Exception error){
            if(cachedAttempt)app.getSharedPreferences("modules",0).edit().remove("cached-"+id).apply();
            UpdateProgress.publish(id,error.getMessage()==null?"Update failed. Tap again to retry.":error.getMessage(),-1,false);
        }finally{UpdateProgress.end(id);activeDownload=null;activeId="";downloading.set(false);if(partial!=null)partial.delete();}},"AMP add-on download").start();
    }
    static void validate(Context c,File apk,String pkg,long version,String expectedSigner)throws Exception{
        PackageManager pm=c.getPackageManager();PackageInfo incoming=pm.getPackageArchiveInfo(apk.toString(),PackageManager.GET_SIGNING_CERTIFICATES|PackageManager.GET_META_DATA),base=pm.getPackageInfo(BASE,PackageManager.GET_SIGNING_CERTIFICATES);
        if(incoming==null||!pkg.equals(incoming.packageName)||incoming.getLongVersionCode()!=version||incoming.signingInfo==null||base.signingInfo==null)throw new IOException("Invalid AMP companion APK");
        Set<String> a=new HashSet<>(),b=new HashSet<>();for(Signature s:incoming.signingInfo.getApkContentsSigners())a.add(AppUpdate.hex(MessageDigest.getInstance("SHA-256").digest(s.toByteArray())));for(Signature s:base.signingInfo.getApkContentsSigners())b.add(AppUpdate.hex(MessageDigest.getInstance("SHA-256").digest(s.toByteArray())));
        if(a.size()!=1||!a.equals(b)||!a.contains(expectedSigner.toLowerCase(Locale.ROOT)))throw new IOException("Module signing identity differs from AMP Player");
        Bundle meta=incoming.applicationInfo.metaData;if(meta==null||meta.getInt("amp.api")!=1||meta.getInt("amp.minCore")>BuildConfig.VERSION_CODE||!pkg.equals(BASE+"."+meta.getString("amp.module")))throw new IOException("Incompatible module interface");
        try{if(pm.getPackageInfo(pkg,0).getLongVersionCode()>version)throw new IOException("A newer module is already installed");}catch(PackageManager.NameNotFoundException ignored){}
    }
    static void installPending(Activity activity){
        if(activity.isDestroyed()||activity.isFinishing())return;
        SharedPreferences prefs=activity.getSharedPreferences("modules",0);String path=prefs.getString("pending",""),id=prefs.getString("pending-id","");
        if(path.isEmpty()||!prefs.getBoolean("install_requested",true))return;
        try{File file=new File(path),root=new File(activity.getFilesDir(),"updates");
            if(!file.getCanonicalPath().startsWith(root.getCanonicalPath()+File.separator))throw new IOException("Invalid add-on download path");
            validate(activity,file,prefs.getString("package",""),prefs.getLong("version",0),prefs.getString("signer",""));
            if(!activity.getPackageManager().canRequestPackageInstalls()){
                if(!prefs.getBoolean("permission_prompted",false)){prefs.edit().putBoolean("permission_prompted",true).apply();UpdateProgress.publish(id,"Allow installation, then return here",100,false);activity.startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+activity.getPackageName())));}return;
            }
            // Keep the verified APK and receipt if Android installation is cancelled or fails.
            prefs.edit().putBoolean("install_requested",false).remove("permission_prompted").apply();
            Uri uri=FileProvider.getUriForFile(activity,activity.getPackageName()+".updates",file);
            activity.startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(uri,"application/vnd.android.package-archive").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
            UpdateProgress.publish(id,"Approve Android installation. Tap Install again if unsuccessful.",100,false);
        }catch(Exception error){prefs.edit().putBoolean("install_requested",false).apply();UpdateProgress.publish(id,"Installation did not open: "+error.getMessage(),100,false);}
    }
}
