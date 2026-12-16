package cloud.gitwide.ampverse;
import java.io.*;import java.net.*;import java.nio.charset.StandardCharsets;import java.security.MessageDigest;import java.util.*;import java.util.concurrent.*;import java.util.concurrent.atomic.*;import org.json.*;
/** Event-driven RFC6455 source snapshots. No timer, status GET, or reconnection loop. */
final class PhoneRemoteEvents implements AutoCloseable {
 interface Snapshot {JSONObject get()throws Exception;}
 private final Snapshot snapshot;private final Set<Peer> peers=ConcurrentHashMap.newKeySet();private volatile boolean closed;
 private final ThreadPoolExecutor events=new ThreadPoolExecutor(1,1,0,TimeUnit.MILLISECONDS,new ArrayBlockingQueue<>(8),r->daemon(r,"phone-remote-events"));
 private final AtomicLong revision=new AtomicLong();private final AtomicBoolean scheduled=new AtomicBoolean();
 PhoneRemoteEvents(Snapshot snapshot){this.snapshot=snapshot;}
 private static Thread daemon(Runnable work,String name){Thread t=new Thread(work,name);t.setDaemon(true);return t;}
 synchronized boolean accept(Socket socket,Map<String,String> headers,java.util.function.BooleanSupplier allowed)throws Exception{
  if(closed||peers.size()>=4)return false;
  String key=headers.getOrDefault("sec-websocket-key","");byte[] decoded;try{decoded=Base64.getDecoder().decode(key);}catch(IllegalArgumentException invalid){throw new IOException("Invalid WebSocket key");}
  if(decoded.length!=16||!"13".equals(headers.get("sec-websocket-version"))||!"websocket".equalsIgnoreCase(headers.get("upgrade"))||!Arrays.asList(headers.getOrDefault("connection","").toLowerCase(Locale.ROOT).replace(" ","").replace("\t","").split(",")).contains("upgrade"))throw new IOException("WebSocket subscription required");
  String accepted=Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-1").digest((key+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").getBytes(StandardCharsets.US_ASCII)));
  OutputStream output=socket.getOutputStream();output.write(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: "+accepted+"\r\n\r\n").getBytes(StandardCharsets.US_ASCII));output.flush();socket.setSoTimeout(0);
  Peer peer=new Peer(socket,allowed);peers.add(peer);try{events.execute(()->{try{peer.offer(snapshot.get());}catch(Exception failure){peer.close();}});}catch(RejectedExecutionException stopped){peer.close();return true;}daemon(peer::read,"phone-remote-events-reader").start();return true;
 }
 void changed(){revision.incrementAndGet();schedule();}
 private void schedule(){if(closed||peers.isEmpty()||!scheduled.compareAndSet(false,true))return;try{events.execute(()->{long seen=-1;try{do{seen=revision.get();JSONObject value=snapshot.get();for(Peer peer:peers)peer.offer(value);}while(!closed&&revision.get()!=seen);}catch(Exception failure){for(Peer peer:peers)peer.close();}finally{scheduled.set(false);if(!closed&&revision.get()!=seen)schedule();}});}catch(RejectedExecutionException stopped){scheduled.set(false);}}
 static String signature(JSONObject state)throws Exception{JSONObject copy=new JSONObject(state.toString()),amp=copy.optJSONObject("amp");if(amp!=null){amp.remove("position_ms");amp.remove("anchor_monotonic_ms");}return copy.toString();}
 final class Peer implements AutoCloseable {
  private final Socket socket;private final ThreadPoolExecutor writes=new ThreadPoolExecutor(1,1,0,TimeUnit.MILLISECONDS,new ArrayBlockingQueue<>(1),r->daemon(r,"phone-remote-events-write"),new ThreadPoolExecutor.DiscardOldestPolicy());
  private volatile boolean ended;private String offered;private final Object sendLock=new Object();
  private final java.util.function.BooleanSupplier allowed;
  Peer(Socket socket,java.util.function.BooleanSupplier allowed){this.socket=socket;this.allowed=allowed;}
  synchronized void offer(JSONObject state)throws Exception{if(!allowed.getAsBoolean()){close();return;}String key=signature(state);if(ended||key.equals(offered))return;offered=key;byte[] bytes=state.toString().getBytes(StandardCharsets.UTF_8);if(bytes.length>65536){close();return;}try{writes.execute(()->{try{frame(1,bytes);}catch(IOException failure){close();}});}catch(RejectedExecutionException stopped){close();}}
  private void frame(int opcode,byte[] bytes)throws IOException{synchronized(sendLock){if(ended)return;if(!allowed.getAsBoolean()){close();return;}OutputStream out=socket.getOutputStream();out.write(0x80|opcode);if(bytes.length<=125)out.write(bytes.length);else if(bytes.length<=65535){out.write(126);out.write(bytes.length>>>8);out.write(bytes.length);}else{out.write(127);for(int shift=56;shift>=0;shift-=8)out.write((int)(((long)bytes.length)>>>shift));}out.write(bytes);out.flush();}}
  private byte[] bytes(InputStream in,int count)throws IOException{byte[] result=new byte[count];for(int at=0;at<count;){int read=in.read(result,at,count-at);if(read<0)throw new EOFException();at+=read;}return result;}
  void read(){try{InputStream in=socket.getInputStream();while(!ended){int first=in.read(),second=in.read();if(first<0||second<0)break;int opcode=first&15,length=second&127;if((first&0x80)==0||(first&0x70)!=0||(second&0x80)==0||length>125||!(opcode==8||opcode==9||opcode==10))break;byte[] mask=bytes(in,4),payload=bytes(in,length);for(int i=0;i<length;i++)payload[i]^=mask[i%4];if(opcode==8){frame(8,payload);break;}if(opcode==9){final byte[] pong=payload;writes.execute(()->{try{frame(10,pong);}catch(IOException failure){close();}});}}}catch(Exception disconnected){}finally{close();}}
  @Override public void close(){if(ended)return;ended=true;peers.remove(this);try{socket.close();}catch(IOException ignored){}writes.shutdownNow();}
 }
 @Override public void close(){closed=true;for(Peer peer:peers)peer.close();events.shutdownNow();}
}
