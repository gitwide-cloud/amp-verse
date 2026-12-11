package cloud.gitwide.ampverse;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Environment;
import java.io.*;
import java.util.*;

/**
 * Where offline playlist downloads live (wish list 4). Always AMP Verse's own
 * app folder on the chosen storage — phone or an SD card / USB drive — so
 * syncing and cleanup can only ever touch AMP Verse downloads, never the
 * user's own music folders. Records inside the folder are relative, so moving
 * the whole folder keeps every offline playlist valid.
 */
final class OfflineStorage {
    static final String PREFS="setup",VOLUME="offline-volume",LIMIT="offline-limit-bytes";
    static final String FOLDER="radio-offline";
    private static final String MOVING=FOLDER+".moving-";
    /** Keep this much free on the device no matter what the limit says. */
    static final long RESERVE=300L*1024*1024;

    static final class Volume {
        final String id,label;final File base;
        Volume(String id,String label,File base){this.id=id;this.label=label;this.base=base;}
        File folder(){return new File(base,FOLDER);}
        long free(){try{return base.getUsableSpace();}catch(SecurityException e){return 0;}}
    }

    private static SharedPreferences prefs(Context c){return c.getSharedPreferences(PREFS,0);}

    /** Phone storage first, then each removable volume that is mounted now. */
    static List<Volume> volumes(Context c){
        List<Volume> result=new ArrayList<>();
        result.add(new Volume("phone","Phone storage",c.getFilesDir()));
        File[] external=c.getExternalFilesDirs(null);
        int card=0;
        for(int i=1;i<external.length;i++){
            File dir=external[i];
            if(dir==null)continue;
            try{if(!Environment.MEDIA_MOUNTED.equals(Environment.getExternalStorageState(dir))||!Environment.isExternalStorageRemovable(dir))continue;}catch(IllegalArgumentException e){continue;}
            card++;
            result.add(new Volume("removable-"+i,card==1?"SD card / USB":"SD card / USB "+card,dir));
        }
        return result;
    }
    static Volume selected(Context c){
        String id=prefs(c).getString(VOLUME,"phone");
        for(Volume v:volumes(c))if(v.id.equals(id))return v;
        return volumes(c).get(0);
    }
    /** The offline downloads folder. Falls back to phone storage if the card is gone. */
    static File root(Context c){return selected(c).folder();}

    static long limit(Context c){return prefs(c).getLong(LIMIT,0);}
    static void setLimit(Context c,long bytes){prefs(c).edit().putLong(LIMIT,Math.max(0,bytes)).apply();}

    static long used(File folder){
        if(folder==null||!folder.exists())return 0;
        if(folder.isFile())return folder.length();
        long total=0;File[] children=folder.listFiles();
        if(children!=null)for(File child:children)if(!java.nio.file.Files.isSymbolicLink(child.toPath()))total+=used(child);
        return total;
    }
    static long used(Context c){return used(root(c));}

    /** Refuse to start a download when the limit is reached or the device is nearly full. */
    static void requireRoom(Context c)throws IOException{
        Volume v=selected(c);long limit=limit(c);
        if(limit>0&&used(v.folder())>=limit)throw new IOException("Offline downloads reached your "+size(limit)+" limit. Raise it in Settings › Music and downloads, or remove an offline playlist.");
        if(v.free()<RESERVE)throw new IOException(v.label+" is almost full ("+size(v.free())+" free). Free up space or choose other storage in Settings › Music and downloads.");
    }
    /** True when downloads use more than 90% of the limit (warn before it's full). */
    static boolean nearlyFull(Context c){long limit=limit(c);return limit>0&&used(c)>=limit*9/10;}

    static String size(long bytes){
        if(bytes>=1024L*1024*1024)return String.format(Locale.US,"%.1f GB",bytes/1073741824.0);
        return String.format(Locale.US,"%d MB",bytes/1048576);
    }

    /**
     * Switch storage. With moveExisting, downloads are copied to the new
     * storage, every copied file is checked, and the copy is merged into
     * whatever AMP Verse downloads are already there. Nothing on the new
     * storage is deleted: a folder with the same name is set aside as
     * ".kept-…" instead. Only after the merge succeeds is the setting
     * switched and the old folder removed. Any failure leaves both sides as
     * they were. Run off the main thread; playback must be stopped.
     */
    static void change(Context c,String volumeId,boolean moveExisting)throws IOException{
        Volume from=selected(c),to=null;
        for(Volume v:volumes(c))if(v.id.equals(volumeId))to=v;
        if(to==null)throw new IOException("That storage is not available now");
        if(to.id.equals(from.id))return;
        File source=from.folder(),target=to.folder();
        if(moveExisting&&source.isDirectory()){
            long needed=used(source);
            if(to.free()-RESERVE<needed)throw new IOException("Not enough space on "+to.label+": needs "+size(needed)+", "+size(to.free())+" free");
            File staging=new File(to.base,MOVING+UUID.randomUUID());
            try{
                copyTree(source,staging);
                verifyTree(source,staging);
                merge(staging,target);
            }catch(IOException|RuntimeException failure){
                // Retain staging if publication or rollback could not finish.
                // The original downloads have not been removed.
                throw new IOException("Could not move downloads; originals and recovery copies were kept",failure);
            }
            deleteTree(staging);
            if(!prefs(c).edit().putString(VOLUME,to.id).commit())throw new IOException("Could not save the new storage choice; downloads were copied and the originals kept");
            deleteTree(source);
        }else{
            prefs(c).edit().putString(VOLUME,to.id).commit();
        }
    }
    /** Every copied file must exist with the same size as its original. */
    private static void verifyTree(File from,File to)throws IOException{
        if(java.nio.file.Files.isSymbolicLink(from.toPath()))return;
        if(from.isDirectory()){
            if(!to.isDirectory())throw new IOException("Copy check failed: "+from.getName()+" is missing");
            File[] children=entries(from);for(File child:children)verifyTree(child,new File(to,child.getName()));
            return;
        }
        if(!to.isFile()||to.length()!=from.length())throw new IOException("Copy check failed: "+from.getName()+" did not copy completely");
    }
    /**
     * Moves each top-level entry of staging into target. An existing entry
     * with the same name is renamed aside, never deleted. If any step fails,
     * the steps already taken are undone in reverse order.
     */
    private static void merge(File staging,File target)throws IOException{
        if(!target.isDirectory()&&!target.mkdirs())throw new IOException("Cannot create the downloads folder");
        File[] children=entries(staging);
        List<File[]> done=new ArrayList<>(); // {from,to} renames, in order
        try{
            for(File child:children){
                File dest=new File(target,child.getName());
                if(dest.exists()){
                    File aside=new File(target,".kept-"+UUID.randomUUID()+"-"+child.getName());
                    if(!dest.renameTo(aside))throw new IOException("Could not set aside "+child.getName());
                    done.add(new File[]{dest,aside});
                }
                if(!child.renameTo(dest))throw new IOException("Could not finish moving "+child.getName());
                done.add(new File[]{child,dest});
            }
        }catch(IOException failure){
            for(int n=done.size()-1;n>=0;n--){File[] step=done.get(n);//noinspection ResultOfMethodCallIgnored
                if(!step[1].renameTo(step[0]))failure.addSuppressed(new IOException("Recovery copy retained: "+step[1].getName()));}
            throw failure;
        }
    }
    private static File[] entries(File folder)throws IOException{
        File[] files=folder.listFiles();
        if(files==null)throw new IOException("Cannot read downloads folder: "+folder.getName());
        return files;
    }
    private static void copyTree(File from,File to)throws IOException{
        if(java.nio.file.Files.isSymbolicLink(from.toPath()))return;
        if(from.isDirectory()){
            if(!to.isDirectory()&&!to.mkdirs())throw new IOException("Cannot create "+to.getName());
            File[] children=entries(from);for(File child:children)copyTree(child,new File(to,child.getName()));
            return;
        }
        try(InputStream in=new FileInputStream(from);OutputStream out=new FileOutputStream(to)){
            byte[] buffer=new byte[65536];int n;while((n=in.read(buffer))!=-1)out.write(buffer,0,n);
        }
    }
    /** Only ever called on AMP Verse's own downloads folder (or its staging copy). */
    private static void deleteTree(File file){
        if(file==null||!file.exists())return;
        String name=file.getName();
        if(!name.equals(FOLDER)&&!name.startsWith(MOVING)&&!isInside(file))return;
        File[] children=java.nio.file.Files.isSymbolicLink(file.toPath())?null:file.listFiles();
        if(children!=null)for(File child:children)deleteTree(child);
        //noinspection ResultOfMethodCallIgnored
        file.delete();
    }
    private static boolean isInside(File file){
        for(File p=file.getParentFile();p!=null;p=p.getParentFile()){
            String n=p.getName();if(n.equals(FOLDER)||n.startsWith(MOVING))return true;
        }
        return false;
    }
}
