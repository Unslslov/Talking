package local.talking.mic;
import android.app.*;
import android.content.*;
import android.media.*;
import android.os.*;
import java.io.*;
import java.net.*;
import java.security.KeyStore;
import java.security.cert.CertificateFactory;
import javax.net.ssl.*;

public class Mic extends Service {
    static volatile boolean running;
    static volatile String message="Микрофон выключен";
    volatile boolean stopped;
    volatile Socket socket;
    volatile AudioRecord recorder;
    public IBinder onBind(Intent intent){return null;}
    public int onStartCommand(Intent intent,int flags,int id){
        if(intent==null || "stop".equals(intent.getAction())){stopSelf();return START_NOT_STICKY;}
        if(running)return START_NOT_STICKY;
        getSystemService(NotificationManager.class).createNotificationChannel(
            new NotificationChannel("mic","Микрофон Talking",NotificationManager.IMPORTANCE_LOW));
        PendingIntent stop=PendingIntent.getService(this,1,new Intent(this,Mic.class).setAction("stop"),PendingIntent.FLAG_IMMUTABLE);
        PendingIntent open=PendingIntent.getActivity(this,2,new Intent(this,Main.class),PendingIntent.FLAG_IMMUTABLE);
        startForeground(17,new Notification.Builder(this,"mic")
            .setContentTitle("Talking Mic").setContentText("Микрофон для компьютера по Wi-Fi")
            .setSmallIcon(android.R.drawable.ic_btn_speak_now).setOngoing(true).setContentIntent(open)
            .addAction(android.R.drawable.ic_media_pause,"Стоп",stop).build());
        running=true;message="Подключаюсь к ПК…";
        new Thread(()->transfer(intent.getStringExtra("host"),intent.getStringExtra("pin")),"Talking Mic").start();
        return START_NOT_STICKY;
    }
    void transfer(String host,String pin){
        AudioRecord mic=null;
        String fault="Не удалось подключиться. Проверь IP, Wi-Fi и приёмник на ПК.";
        try{
            KeyStore store=KeyStore.getInstance(KeyStore.getDefaultType());
            store.load(null,null);
            try(InputStream cert=getAssets().open("pc.crt")){
                store.setCertificateEntry("pc",CertificateFactory.getInstance("X.509").generateCertificate(cert));
            }
            TrustManagerFactory trust=TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
            trust.init(store);
            SSLContext tls=SSLContext.getInstance("TLS");
            tls.init(null,trust.getTrustManagers(),null);
            try(SSLSocket s=(SSLSocket)tls.getSocketFactory().createSocket()){
                socket=s;if(stopped)return;
                s.connect(new InetSocketAddress(host,48765),6000);s.setSoTimeout(7000);
                s.startHandshake();s.setTcpNoDelay(true);
                OutputStream out=s.getOutputStream();
                out.write(pin.getBytes("US-ASCII"));out.flush();
                fault="Код не принят. Проверь код и состояние Talking.";
                if(s.getInputStream().read()!=1)throw new IOException();
                if(stopped)return;
                fault="Не удалось включить микрофон. Проверь разрешения и другие приложения.";
                int fmt=AudioFormat.ENCODING_PCM_16BIT, mono=AudioFormat.CHANNEL_IN_MONO;
                int min=AudioRecord.getMinBufferSize(16000,mono,fmt);
                if(min<0)throw new IOException();
                mic=new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION,16000,mono,fmt,Math.max(min*2,7680));
                recorder=mic;
                if(stopped)return;
                mic.startRecording();
                if(mic.getRecordingState()!=AudioRecord.RECORDSTATE_RECORDING)throw new IOException();
                message="●  Звук передаётся на ПК";
                fault="Связь с Talking прервалась. Подключись заново.";
                byte[] audio=new byte[960];
                while(!stopped){
                    for(int offset=0;offset<audio.length;){
                        int n=mic.read(audio,offset,audio.length-offset);
                        if(n<=0)throw new IOException();
                        offset+=n;
                    }
                    out.write(audio);
                    if(s.getInputStream().read()!=1)throw new IOException();
                }
            }
        }catch(Exception e){if(!stopped)message=fault;}
        finally{
            recorder=null;
            if(mic!=null)mic.release();
            if(!stopped)stopSelf();
        }
    }
    public void onDestroy(){
        stopped=true; running=false;
        if(message.startsWith("●")||message.startsWith("Подключаюсь"))message="Микрофон выключен";
        AudioRecord r=recorder;if(r!=null)try{r.stop();}catch(Exception ignored){}
        Socket s=socket;if(s!=null)new Thread(()->{try{s.close();}catch(Exception ignored){}}).start();
        stopForeground(true);super.onDestroy();
    }
}
