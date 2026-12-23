package local.talking.mic;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import android.Manifest;
import java.net.*;

public class Main extends Activity {
    EditText ip, code;
    Button toggle;
    TextView status;
    final Handler timer=new Handler(Looper.getMainLooper());
    final int ink=0xff101116, purple=0xffb2a1ff, white=0xfff5f5fb, muted=0xffafb1c6;
    int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    LinearLayout body;
    void add(View v,int gap){
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
        lp.topMargin=dp(gap); body.addView(v,lp);
    }
    void style(View v,int color){
        GradientDrawable bg=new GradientDrawable(); bg.setColor(color); bg.setCornerRadius(dp(15));
        v.setBackground(bg);v.setPadding(dp(16),dp(15),dp(16),dp(15));
    }
    TextView text(String s,int size,int color,int gap){
        TextView t=new TextView(this); t.setText(s);t.setTextColor(color);t.setTextSize(size);add(t,gap);return t;
    }
    EditText field(String s,int kind){
        EditText t=new EditText(this);t.setTextColor(white);t.setHintTextColor(muted);t.setSingleLine();
        t.setInputType(kind);t.setHint(s);style(t,0xff222431);add(t,8);return t;
    }
    public void onCreate(Bundle b){
        super.onCreate(b);
        ScrollView scroll=new ScrollView(this);scroll.setBackgroundColor(ink);
        body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(dp(24),dp(46),dp(24),dp(36));scroll.addView(body);setContentView(scroll);
        text("T A L K I N G   /   W I - F I",13,purple,0);
        text("Микрофон",32,white,16).setTypeface(Typeface.DEFAULT_BOLD);
        text("На ПК открой Talking → Микрофон → Wi-Fi. Телефон и ПК должны быть в одной сети.",16,muted,10);
        text("Адрес компьютера",14,white,26);
        ip=field("IPv4 компьютера",InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        ip.setText(getPreferences(0).getString("host",""));
        text("Код из Talking",14,white,18);
        code=field("6 цифр",InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        code.setFilters(new InputFilter[]{new InputFilter.LengthFilter(6)});code.setSaveEnabled(false);
        toggle=new Button(this);toggle.setAllCaps(false);toggle.setTextSize(17);toggle.setTextColor(ink);
        add(toggle,25);toggle.setOnClickListener(v->{if(Mic.running)stopService(new Intent(this,Mic.class));else start();});
        status=text("",16,0xff64e3c2,18);
        text("После подключения скажи слово активации из настроек Talking и свою команду. Можно вернуться в PhoneBox. Для отключения нажми «Стоп» в уведомлении.",15,muted,16);
    }
    void start(){
        String host=ip.getText().toString().trim(), pin=code.getText().toString();
        try {
            if(!host.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}") || !InetAddress.getByName(host).isSiteLocalAddress())
                throw new IllegalArgumentException();
        } catch(Exception e){Mic.message="Проверь локальный IPv4-адрес ПК.";return;}
        if(!pin.matches("[0-9]{6}")){Mic.message="Введи шестизначный код с ПК.";return;}
        if(checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED){
            requestPermissions(Build.VERSION.SDK_INT>=33?new String[]{Manifest.permission.RECORD_AUDIO,Manifest.permission.POST_NOTIFICATIONS}:new String[]{Manifest.permission.RECORD_AUDIO},1);
            return;
        }
        getPreferences(0).edit().putString("host",host).apply();
        try{
            startForegroundService(new Intent(this,Mic.class).putExtra("host",host).putExtra("pin",pin));
            code.setText("");code.clearFocus();
        }catch(Exception e){Mic.message="Не удалось запустить микрофон. Проверь разрешения.";}
    }
    public void onRequestPermissionsResult(int req,String[] permissions,int[] results){
        super.onRequestPermissionsResult(req,permissions,results);
        if(req==1 && results.length>0 && results[0]==PackageManager.PERMISSION_GRANTED) start();
        else Mic.message="Разреши доступ к микрофону в настройках Android.";
    }
    final Runnable render=new Runnable(){
        public void run(){
            boolean live=Mic.running;
            ip.setEnabled(!live);code.setEnabled(!live);
            toggle.setText(live?"Остановить":"Подключить микрофон");
            style(toggle,live?0xffffaa9b:purple);
            status.setText(Mic.message);
            timer.postDelayed(this,450);
        }
    };
    public void onResume(){super.onResume();render.run();}
    public void onPause(){timer.removeCallbacks(render);super.onPause();}
}
