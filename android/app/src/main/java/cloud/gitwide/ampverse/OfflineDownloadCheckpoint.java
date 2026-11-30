package cloud.gitwide.ampverse;

import org.json.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.function.BooleanSupplier;

/** Only verified, app-owned partial audio survives an interrupted explicit download. */
final class OfflineDownloadCheckpoint {
    private static final int MAX_JSON=8*1024*1024;
    final File stage;
    private final File base,pointer,data;
    private final String selection;
    private final int total;
    private OfflineDownloadCheckpoint(File base,File pointer,File stage,String selection,int total){
        this.base=base;this.pointer=pointer;this.stage=stage;this.selection=selection;this.total=total;data=new File(stage,".resume");
    }
    static String hash(String text)throws Exception{return hex(MessageDigest.getInstance("SHA-256").digest(text.getBytes(StandardCharsets.UTF_8)));}
    private static String hex(byte[] bytes){StringBuilder out=new StringBuilder();for(byte b:bytes)out.append(String.format(Locale.ROOT,"%02x",b&255));return out.toString();}
    private static File checkedStage(File base,String name)throws IOException{
        if(!name.matches("\\.library-pending-[0-9a-f-]{36}"))throw new IOException("Interrupted download folder is invalid");
        File stage=new File(base,name);
        if(!stage.getCanonicalFile().getParentFile().equals(base.getCanonicalFile())||Files.isSymbolicLink(stage.toPath()))throw new IOException("Interrupted download left app storage");
        return stage;
    }
    static OfflineDownloadCheckpoint open(File base,File pointer,String selection,int total)throws Exception{
        if(!selection.matches("[0-9a-f]{64}")||total<1||total>40000)throw new IOException("Invalid playlist download selection");
        if(pointer.isFile()){
            JSONObject saved=read(pointer,8192);File stage=checkedStage(base,saved.getString("folder"));
            if(stage.isDirectory()){
                if(Files.isSymbolicLink(new File(stage,".resume").toPath())||Files.isSymbolicLink(new File(stage,".resume/items").toPath()))throw new IOException("Interrupted download records left app storage");
                JSONObject header=read(new File(stage,".resume/header.json"),8192);
                if(saved.optInt("version")!=1||header.optInt("version")!=1||!selection.equals(header.getString("selection"))||total!=header.getInt("total"))throw new IOException("This playlist changed. Discard its interrupted download, then download it again.");
                return new OfflineDownloadCheckpoint(base,pointer,stage,selection,total);
            }
            Files.delete(pointer.toPath());
        }
        File stage=checkedStage(base,".library-pending-"+UUID.randomUUID());
        if(!new File(stage,".resume/items").mkdirs())throw new IOException("Cannot keep download progress on this phone");
        OfflineDownloadCheckpoint result=new OfflineDownloadCheckpoint(base,pointer,stage,selection,total);
        write(new File(stage,".resume/header.json"),new JSONObject().put("version",1).put("selection",selection).put("total",total));
        result.progress(0);return result;
    }
    Map<String,JSONObject> items(BooleanSupplier cancelled)throws Exception{
        Map<String,JSONObject> out=new LinkedHashMap<>();Set<String> retained=new HashSet<>();
        File[] records=new File(data,"items").listFiles();if(records==null)throw new IOException("Interrupted song records are unavailable");
        if(records.length>total)throw new IOException("Interrupted playlist exceeds its song limit");
        for(File record:records){
            if(cancelled.getAsBoolean())throw new IOException("Download cancelled");
            if(!record.getName().matches("[0-9a-f]{64}\\.json")||Files.isSymbolicLink(record.toPath()))throw new IOException("Invalid interrupted song record");
            JSONObject value=read(record,MAX_JSON),item=value.getJSONObject("item");String path=value.getString("path"),key=hash(path),name=item.getString("file"),sha=item.getString("sha256");
            if(path.isEmpty()||path.length()>8192||!record.getName().equals(key+".json")||!name.matches("track-"+key+"\\.[A-Za-z0-9]{1,8}")||!sha.matches("[0-9a-f]{64}"))throw new IOException("Interrupted song identity changed");
            File audio=new File(stage,name);long size=item.getLong("bytes");
            if(Files.isSymbolicLink(audio.toPath()))throw new IOException("Interrupted audio left app storage");
            if(size>0&&size<=536870912L&&audio.isFile()&&audio.length()==size&&sha.equals(checksum(audio,cancelled))){out.put(path,item);retained.add(name);}
            else{Files.deleteIfExists(audio.toPath());Files.delete(record.toPath());}
        }
        // A crash may finish a file before its record is committed. It is not a verified copy.
        File[] files=stage.listFiles();if(files!=null)for(File file:files)if(file.getName().matches("track-[0-9a-f]{64}\\.[A-Za-z0-9]{1,8}")&&!retained.contains(file.getName()))Files.deleteIfExists(file.toPath());
        return out;
    }
    private static String checksum(File file,BooleanSupplier cancelled)throws Exception{
        MessageDigest digest=MessageDigest.getInstance("SHA-256");
        try(InputStream in=new FileInputStream(file)){byte[] buffer=new byte[65536];int n;while((n=in.read(buffer))!=-1){if(cancelled.getAsBoolean())throw new IOException("Download cancelled");digest.update(buffer,0,n);}}
        return hex(digest.digest());
    }
    JSONArray conflicts()throws Exception{File file=new File(data,"conflicts.json");return file.isFile()?read(file,MAX_JSON).getJSONArray("items"):new JSONArray();}
    void record(String path,JSONObject item,JSONArray conflicts)throws Exception{
        write(new File(data,"items/"+hash(path)+".json"),new JSONObject().put("path",path).put("item",item));
        if(conflicts.length()>0)write(new File(data,"conflicts.json"),new JSONObject().put("items",conflicts));
    }
    void progress(int completed)throws Exception{
        if(completed<0||completed>total)throw new IOException("Invalid download progress");
        write(pointer,new JSONObject().put("version",1).put("folder",stage.getName()).put("selection",selection).put("count",completed).put("total",total));
    }
    static JSONObject progress(File base,File pointer)throws Exception{
        if(!pointer.isFile())return null;JSONObject saved=read(pointer,8192);File stage=checkedStage(base,saved.getString("folder"));
        if(!stage.isDirectory())return null;
        int count=saved.getInt("count"),total=saved.getInt("total");if(saved.optInt("version")!=1||count<0||count>total||total<1||total>40000)throw new IOException("Invalid interrupted download progress");return saved;
    }
    void finish(File published)throws Exception{
        if(!published.getCanonicalFile().getParentFile().equals(base.getCanonicalFile())||Files.isSymbolicLink(published.toPath()))throw new IOException("Published copy left app storage");
        remove(new File(published,".resume"));Files.deleteIfExists(pointer.toPath());
    }
    static void discard(File base,File pointer)throws Exception{
        if(!pointer.isFile())return;JSONObject saved=read(pointer,8192);remove(checkedStage(base,saved.getString("folder")));Files.deleteIfExists(pointer.toPath());
    }
    static void cleanAbandoned(File base,File pointers)throws Exception{
        Set<String> retained=new HashSet<>();File[] records=pointers.listFiles();
        if(records!=null)for(File file:records){if(!file.getName().matches("[0-9a-f]{64}\\.json"))continue;JSONObject saved=read(file,8192);retained.add(checkedStage(base,saved.getString("folder")).getName());}
        File[] stages=base.listFiles();if(stages!=null)for(File stage:stages)if(stage.getName().matches("\\.library-pending-[0-9a-f-]{36}")&&!retained.contains(stage.getName()))remove(stage);
    }
    private static JSONObject read(File file,int maximum)throws Exception{
        if(Files.isSymbolicLink(file.toPath())||file.length()>maximum)throw new IOException("Interrupted download record is invalid");
        try(InputStream in=new FileInputStream(file)){ByteArrayOutputStream bytes=new ByteArrayOutputStream();byte[] buffer=new byte[8192];int n;while((n=in.read(buffer))!=-1){if(bytes.size()+n>maximum)throw new IOException("Interrupted download record exceeds its limit");bytes.write(buffer,0,n);}return new JSONObject(bytes.toString("UTF-8"));}
    }
    private static void write(File file,JSONObject value)throws Exception{
        File parent=file.getParentFile();if(!parent.isDirectory()&&!parent.mkdirs())throw new IOException("Cannot save download progress");
        byte[] bytes=value.toString().getBytes(StandardCharsets.UTF_8);if(bytes.length>MAX_JSON)throw new IOException("Download progress exceeds its limit");
        File temporary=new File(parent,".writing-"+UUID.randomUUID());
        try{try(FileOutputStream out=new FileOutputStream(temporary)){out.write(bytes);out.getFD().sync();}Files.move(temporary.toPath(),file.toPath(),StandardCopyOption.ATOMIC_MOVE,StandardCopyOption.REPLACE_EXISTING);}finally{Files.deleteIfExists(temporary.toPath());}
    }
    private static void remove(File file)throws IOException{
        if(!Files.isSymbolicLink(file.toPath())){File[] children=file.listFiles();if(children!=null)for(File child:children)remove(child);}
        Files.deleteIfExists(file.toPath());
    }
}
