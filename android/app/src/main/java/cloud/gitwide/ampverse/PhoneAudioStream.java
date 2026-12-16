package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;

/** Explicit live master output. Serves only current MP3 packets, never files or a replay buffer. */
final class PhoneAudioStream implements PhoneLiveSession.Transport, AutoCloseable {
    static final PhoneLiveSession.Identity IDENTITY=new PhoneLiveSession.Identity("phone-master","live-master","live-audio");
    private static final byte[] END=new byte[0];
    private final ServerSocket server;
    private final String path="/live/"+UUID.randomUUID()+".mp3";
    private final Set<Socket> sockets=ConcurrentHashMap.newKeySet();
    private final Set<BlockingQueue<byte[]>> listeners=ConcurrentHashMap.newKeySet();
    private final Map<BlockingQueue<byte[]>,Socket> receivers=new ConcurrentHashMap<>();
    private final ThreadPoolExecutor workers=new ThreadPoolExecutor(4,4,0,TimeUnit.SECONDS,new ArrayBlockingQueue<>(4),r->{Thread t=new Thread(r,"phone-live-receiver");t.setDaemon(true);return t;});
    private volatile boolean closed;
    private long sequence;
    PhoneAudioStream(InetAddress bind)throws IOException {
        server=new ServerSocket();try{server.bind(new InetSocketAddress(bind,0),4);}catch(IOException error){server.close();workers.shutdownNow();throw error;}
        Thread accept=new Thread(this::accept,"phone-live-http");accept.setDaemon(true);accept.start();
    }
    String url(String address){return "http://"+(address.contains(":")?"["+address+"]":address)+":"+server.getLocalPort()+path;}
    boolean owns(String url){return url.endsWith(path);}
    public PhoneLiveSession.Identity verify()throws IOException{check();return IDENTITY;}
    public synchronized PhoneLiveSession.Started start(String previous)throws IOException{check();return new PhoneLiveSession.Started(path,sequence,true,true);}
    public synchronized long upload(String token,long next,byte[] packet)throws IOException {
        check();if(!path.equals(token)||next!=sequence)throw new PhoneLiveSession.Rejected("Live output ownership changed");
        for(BlockingQueue<byte[]> listener:listeners)if(!listener.offer(packet.clone())){listeners.remove(listener);listener.clear();listener.offer(END);Socket slow=receivers.remove(listener);if(slow!=null)try{slow.close();}catch(IOException ignored){}}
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
        try(socket){InputStream in=new RequestInput(socket,deadline);String first=line(in);boolean head=first.equals("HEAD "+path+" HTTP/1.1")||first.equals("HEAD "+path+" HTTP/1.0");boolean get=first.equals("GET "+path+" HTTP/1.1")||first.equals("GET "+path+" HTTP/1.0");
            int headers=0;while(!line(in).isEmpty())if(++headers>40)throw new IOException("Too many headers");
            OutputStream out=socket.getOutputStream();
            if(!get&&!head){out.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.US_ASCII));return;}
            if(get){if(closed)return;receivers.put(queue,socket);listeners.add(queue);}
            out.write("HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nCache-Control: no-store\r\nAccept-Ranges: none\r\nConnection: close\r\ntransferMode.dlna.org: Streaming\r\n\r\n".getBytes(StandardCharsets.US_ASCII));out.flush();
            if(head)return;
            while(!closed){byte[] packet=queue.take();if(packet==END)break;out.write(packet);out.flush();}
        }catch(IOException|InterruptedException stopped){if(stopped instanceof InterruptedException)Thread.currentThread().interrupt();}
        finally{listeners.remove(queue);receivers.remove(queue);sockets.remove(socket);}
    }
    public void close(){if(closed)return;closed=true;try{server.close();}catch(IOException ignored){}for(BlockingQueue<byte[]> queue:listeners){queue.clear();queue.offer(END);}for(Socket socket:sockets)try{socket.close();}catch(IOException ignored){}listeners.clear();workers.shutdownNow();}
}
