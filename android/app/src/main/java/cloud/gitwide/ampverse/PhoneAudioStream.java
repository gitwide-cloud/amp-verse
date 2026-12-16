package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;

/** Explicit live master output. Serves only current MP3 packets, never files or a replay buffer. */
final class PhoneAudioStream implements PhoneLiveSession.Transport, AutoCloseable {
    static final PhoneLiveSession.Identity IDENTITY=new PhoneLiveSession.Identity("phone-master","live-master","live-audio");
    static final int MAX_OUTPUTS=4;
    private static final byte[] END=new byte[0];
    private final ServerSocket server;
    private final String path="/live/"+UUID.randomUUID()+".mp3";
    private final Set<Socket> sockets=ConcurrentHashMap.newKeySet();
    private final Set<BlockingQueue<byte[]>> listeners=ConcurrentHashMap.newKeySet();
    private record Receiver(Socket socket,String path) {}
    private final Map<BlockingQueue<byte[]>,Receiver> receivers=new ConcurrentHashMap<>();
    private final Set<String> outputPaths=new HashSet<>();
    private final Map<String,Remote> remotes=new LinkedHashMap<>();
    private final ThreadPoolExecutor workers=new ThreadPoolExecutor(MAX_OUTPUTS,MAX_OUTPUTS,0,TimeUnit.SECONDS,new ArrayBlockingQueue<>(4),r->{Thread t=new Thread(r,"phone-live-receiver");t.setDaemon(true);return t;});
    private volatile boolean closed;
    private long sequence;
    PhoneAudioStream(InetAddress bind)throws IOException {
        server=new ServerSocket();try{server.bind(new InetSocketAddress(bind,0),4);}catch(IOException error){server.close();workers.shutdownNow();throw error;}
        Thread accept=new Thread(this::accept,"phone-live-http");accept.setDaemon(true);accept.start();
    }
    synchronized String url(String address){
        outputPaths.add(path);
        return addressUrl(address,path);
    }
    synchronized String openOutput(String address)throws IOException{
        check();
        if(!server.getInetAddress().getHostAddress().equals(address))throw new IOException("Your network changed. Stop and restart casting.");
        checkCapacity();
        String outputPath="/live/"+UUID.randomUUID()+".mp3";
        outputPaths.add(outputPath);
        return addressUrl(address,outputPath);
    }
    private String addressUrl(String address,String outputPath){
        return "http://"+(address.contains(":")?"["+address+"]":address)+":"+server.getLocalPort()+outputPath;
    }
    synchronized boolean hasOutput(String url){
        String outputPath=outputPath(url);
        return !closed&&outputPath!=null&&outputPaths.contains(outputPath);
    }
    synchronized boolean removeOutput(String url){
        String outputPath=outputPath(url);
        if(outputPath==null||!outputPaths.remove(outputPath))return false;
        receivers.forEach((queue,receiver)->{
            if(receiver.path().equals(outputPath))disconnect(queue);
        });
        return idle();
    }
    synchronized boolean idle(){return outputPaths.isEmpty()&&remotes.isEmpty();}
    synchronized boolean hasRemote(String base){return remotes.containsKey(base);}
    synchronized boolean receivesRemote(String uri){
        for(String base:remotes.keySet())if(PhoneSourceIdentity.receiver(uri,base))return true;
        return false;
    }
    private void checkCapacity()throws IOException{
        if(outputPaths.size()+remotes.size()>=MAX_OUTPUTS)throw new IOException("Stop a receiver before adding another.");
    }
    synchronized void openRemote(String base,PhoneLiveSession session,Consumer<String> feedback,Runnable vacant)throws IOException{
        check();
        if(remotes.containsKey(base))throw new IOException("Already casting to that receiver.");
        checkCapacity();
        Remote remote=new Remote(base,session,feedback,vacant);
        remotes.put(base,remote);
        Thread sender=new Thread(remote::send,"phone-amp-cast-receiver");
        sender.setDaemon(true);sender.start();
    }
    synchronized boolean removeRemote(String base){
        Remote current=remotes.remove(base);
        if(current==null)return false;
        current.cancel();
        return idle();
    }
    private final class Remote{
        final String base;
        final PhoneLiveSession session;
        final Consumer<String> feedback;
        final Runnable vacant;
        final BlockingQueue<byte[]> packets=new ArrayBlockingQueue<>(32);
        volatile boolean stopping,ready;
        Remote(String base,PhoneLiveSession session,Consumer<String> feedback,Runnable vacant){
            this.base=base;this.session=session;this.feedback=feedback;this.vacant=vacant;
        }
        void send(){
            String failure=null;
            try{
                session.begin();
                if(!stopping){ready=true;feedback.accept("Cast started");}
                while(!stopping){
                    byte[] packet=packets.take();
                    if(packet==END)break;
                    session.send(packet,packet.length);
                }
            }catch(IOException|RuntimeException error){
                if(!stopping)failure="Receiver could not keep playing";
            }catch(InterruptedException interrupted){Thread.currentThread().interrupt();}
            finally{
                session.finish();
                boolean removed;
                synchronized(PhoneAudioStream.this){removed=remotes.remove(base,this);}
                if(removed&&failure!=null)feedback.accept(failure);
                vacant.run();
            }
        }
        void cancel(){stopping=true;packets.clear();packets.offer(END);session.cancel();}
    }
    private String outputPath(String url){
        URI endpoint=URI.create(url);
        return endpoint.getPort()==server.getLocalPort()?endpoint.getPath():null;
    }
    private void disconnect(BlockingQueue<byte[]> queue){
        listeners.remove(queue);queue.clear();queue.offer(END);
        Receiver receiver=receivers.remove(queue);
        if(receiver!=null)try{receiver.socket().close();}catch(IOException ignored){}
    }
    public PhoneLiveSession.Identity verify()throws IOException{check();return IDENTITY;}
    public synchronized PhoneLiveSession.Started start(String previous)throws IOException{check();return new PhoneLiveSession.Started(path,sequence,true,true);}
    public synchronized long upload(String token,long next,byte[] packet)throws IOException {
        check();if(!path.equals(token)||next!=sequence)throw new PhoneLiveSession.Rejected("Live output ownership changed");
        for(BlockingQueue<byte[]> listener:listeners)if(!listener.offer(packet.clone()))disconnect(listener);
        var iterator=remotes.values().iterator();
        while(iterator.hasNext()){
            Remote remote=iterator.next();
            if(!remote.ready||remote.packets.offer(packet.clone()))continue;
            iterator.remove();
            remote.cancel();
            remote.feedback.accept("Receiver was too slow");
        }
        return ++sequence;
    }
    public void stop(String token){if(path.equals(token))close();}
    public void abort(){close();}
    private void check()throws IOException{if(closed)throw new PhoneLiveSession.Rejected("Phone casting stopped");}
    private void accept(){while(!closed)try{
        Socket socket=server.accept();InetAddress peer=socket.getInetAddress();
        if(!(peer.isSiteLocalAddress()||peer.isLinkLocalAddress()||peer.isLoopbackAddress())){socket.close();continue;}
        socket.setSoTimeout(3000);sockets.add(socket);
        final long deadline=System.nanoTime()+TimeUnit.MILLISECONDS.toNanos(3500);
        try{workers.execute(()->serve(socket,deadline));}catch(RejectedExecutionException busy){sockets.remove(socket);socket.close();}
    }catch(IOException failure){if(!closed)close();}}
    private static String line(InputStream in)throws IOException{
        ByteArrayOutputStream bytes=new ByteArrayOutputStream();int n;
        while((n=in.read())!=-1){if(n=='\n')return bytes.toString("US-ASCII").trim();if(bytes.size()>=2048)throw new IOException("Request too long");bytes.write(n);}throw new EOFException();
    }
    private void serve(Socket socket,long deadline){BlockingQueue<byte[]> queue=new ArrayBlockingQueue<>(32);
        try(socket){
            InputStream in=new RequestInput(socket,deadline);
            String[] request=line(in).split(" ",-1);
            boolean accepted=false,head=false;
            int headers=0;
            while(!line(in).isEmpty())if(++headers>40)throw new IOException("Too many headers");
            OutputStream out=socket.getOutputStream();
            if(request.length==3&&(request[2].equals("HTTP/1.1")||request[2].equals("HTTP/1.0"))){
                head=request[0].equals("HEAD");
                boolean get=request[0].equals("GET");
                synchronized(this){
                    accepted=!closed&&(head||get)&&outputPaths.contains(request[1]);
                    if(accepted&&get){
                        receivers.put(queue,new Receiver(socket,request[1]));
                        listeners.add(queue);
                    }
                }
            }
            if(!accepted){out.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.US_ASCII));return;}
            out.write("HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nCache-Control: no-store\r\nAccept-Ranges: none\r\nConnection: close\r\ntransferMode.dlna.org: Streaming\r\n\r\n".getBytes(StandardCharsets.US_ASCII));out.flush();
            if(head)return;
            while(!closed){byte[] packet=queue.take();if(packet==END)break;out.write(packet);out.flush();}
        }catch(IOException|InterruptedException stopped){if(stopped instanceof InterruptedException)Thread.currentThread().interrupt();}
        finally{listeners.remove(queue);receivers.remove(queue);sockets.remove(socket);}
    }
    public synchronized void close(){if(closed)return;closed=true;outputPaths.clear();for(Remote remote:remotes.values())remote.cancel();remotes.clear();try{server.close();}catch(IOException ignored){}for(BlockingQueue<byte[]> queue:listeners){queue.clear();queue.offer(END);}for(Socket socket:sockets)try{socket.close();}catch(IOException ignored){}listeners.clear();workers.shutdownNow();}
}
