package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.*;
import android.util.AtomicFile;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.channels.*;
import java.util.concurrent.*;
import org.json.*;

/** Service-owned event worker. Never reads/writes files on the playback caller. */
final class PhoneMixReports {
    interface Exported {void done(File file,String error);}
    private final File directory;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ThreadPoolExecutor worker=new ThreadPoolExecutor(1,1,0,TimeUnit.SECONDS,
        new ArrayBlockingQueue<>(128),r->new Thread(r,"phone-mix-reports"));
    private MixReportJournal journal;
    private FileOutputStream ownership;
    private FileLock lock;
    private String blocked;
    private volatile String lastId,status="Loading mix history…";
    private volatile boolean ready;
    private volatile Runnable changed=()->{};
    void onChanged(Runnable callback){changed=callback;main.post(callback);}
    PhoneMixReports(Context context){
        directory=new File(context.getFilesDir(),"mixreports");
        submit(()->{
            if(!directory.isDirectory()&&!directory.mkdirs())throw new IOException("Cannot create mix history folder");
            ownership=new FileOutputStream(new File(directory,"history.lock"),true);
            lock=ownership.getChannel().tryLock();
            if(lock==null)throw new IOException("Mix history is already open");
            AtomicFile file=file();
            if(file.getBaseFile().exists()||new File(file.getBaseFile()+".bak").exists()){
                try(InputStream in=file.openRead()){
                    ByteArrayOutputStream buffer=new ByteArrayOutputStream();byte[] block=new byte[8192];int count;
                    while((count=in.read(block))!=-1){if(buffer.size()+count>8*1024*1024)throw new IOException("Mix history exceeds its limit");buffer.write(block,0,count);}
                    byte[] bytes=buffer.toByteArray();
                    journal=MixReportJournal.read(new String(bytes,StandardCharsets.UTF_8));
                }
            }else journal=new MixReportJournal();
            lastId=journal.lastId();ready=true;status="Mix history ready";
        },true);
    }
    private AtomicFile file(){return new AtomicFile(new File(directory,"history.json"));}
    interface Operation {void run()throws Exception;}
    private boolean submit(Operation action,boolean loading){
        try{worker.execute(()->{
            try{
                if(!loading&&blocked!=null)throw new IOException(blocked);
                action.run();
            }catch(Exception error){status="Mix reports: "+String.valueOf(error.getMessage());if(loading)blocked=status;}
            main.post(()->{changed.run();PlaybackService.phoneStateChanged();});
        });return true;}catch(RejectedExecutionException error){status="Mix report queue is full; this action was not saved";return false;}
    }
    private void save()throws Exception {
        byte[] bytes=journal.json(false).getBytes(StandardCharsets.UTF_8);
        AtomicFile file=file();FileOutputStream out=null;
        try{out=file.startWrite();out.write(bytes);file.finishWrite(out);}
        catch(Exception error){if(out!=null)file.failWrite(out);throw error;}
    }
    String lastId(){return lastId;}
    String status(){return status;}
    boolean ready(){return ready;}
    boolean record(JSONObject record){
        final String text=record.toString();
        return submit(()->{journal.record(new JSONObject(text));lastId=journal.lastId();save();status="Mix recorded";},false);
    }
    boolean end(String id,String phase,double exit,Double energy){return end(id,phase,exit,energy,null);}
    boolean end(String id,String phase,double exit,Double energy,JSONObject limiter){
        final String meter=limiter==null?null:limiter.toString();
        return submit(()->{journal.end(id,phase,exit,energy,meter==null?null:new JSONObject(meter));save();status="Mix recorded";},false);
    }
    boolean flag(String id,String reason){
        long time=System.currentTimeMillis();
        return submit(()->{journal.flag(id,reason,time);save();status="Mix flagged";},false);
    }
    void export(boolean csv,Exported callback){
        if(!submit(()->{
            File result=null;String failure=null;
            try{
                if(journal==null)throw new IOException("Mix history is unavailable");
                File exports=new File(directory,"exports");
                if(!exports.isDirectory()&&!exports.mkdirs())throw new IOException("Cannot create report export");
                result=new File(exports,csv?"flagged-mixes.csv":"flagged-mixes.json");
                byte[] bytes=(csv?journal.csv():journal.flaggedJson()).getBytes(StandardCharsets.UTF_8);
                AtomicFile target=new AtomicFile(result);FileOutputStream out=null;
                try{out=target.startWrite();out.write(bytes);target.finishWrite(out);}
                catch(Exception error){if(out!=null)target.failWrite(out);throw error;}
            }catch(Exception error){failure=String.valueOf(error.getMessage());}
            File exported=result;String error=failure;main.post(()->callback.done(exported,error));
        },true))main.post(()->callback.done(null,status));
    }
    void close(){close(()->{});}
    void close(Runnable finished){
        // The last accepted operation drains before ownership is released.
        worker.shutdown();
        new Thread(()->{try{worker.awaitTermination(Long.MAX_VALUE,TimeUnit.NANOSECONDS);if(lock!=null)lock.release();if(ownership!=null)ownership.close();}catch(InterruptedException error){Thread.currentThread().interrupt();}catch(IOException error){status="Mix history close failed: "+error.getMessage();}finally{main.post(finished);}},"mix-report-close").start();
    }
}
