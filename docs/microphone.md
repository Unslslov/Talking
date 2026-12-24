[← Talking](../README.md)

# Phone microphone

Use a phone as the microphone for the PC, over Wi-Fi or ADB.

## Wi-Fi microphone without ADB

Talking Mic is a separate app for Android 8 and later. Build the APK on your own PC first, as described below. PhoneBox keeps mirroring the screen, while Talking Mic sends the sound to a local receiver. You do not need developer mode or Phone mic in PhoneBox.

1. Turn Listen off. Choose PC microphone → Phone over Wi-Fi and select the computer's IPv4 address on your home network, not a VPN or WSL address.
2. Install `TalkingMic.apk` from the project folder on the phone. To transfer it without a cable, press Install Talking Mic («Установить Talking Mic») and scan the code with the camera. The link works for up to five minutes while the window is open. Installation by QR code uses local HTTP, so do it only on a trusted network. Alternatively, copy the APK over USB as a file, without debugging. If Android asks for permission to install from this source, you can revoke it right after installing. Do not turn off app scanning.
3. On the computer, press the button that gets a PIN and starts listening («Получить PIN и слушать»). Open Talking Mic and enter the PC address without a port and the six-digit code from the PC. Press Connect microphone («Подключить микрофон») and allow the microphone and notifications. Once connected, Talking waits for the wake word. Leave confirmations on for the first test.
4. Say "DeepSeek, what is two plus two". After connecting you can return to PhoneBox. While the service is active, sound is sent continuously, including pauses and nearby conversations. It stops when you press Stop in the Android notification, turn Listen off in Talking or press Ctrl + Alt + F12 on the PC. Create a new code for the next connection. There is no need to reinstall the APK.

The PC and the phone must see each other on the local network. The receiver listens on TCP 48765 only on the selected local IPv4 address. No router setup or port forwarding to the internet is needed. TCP 48766 is used to hand out the APK temporarily. The code works once, for up to five minutes and five wrong attempts. Audio is sent over TLS, and the app verifies the PC's certificate.

The app is built for one particular PC. The private key is in `%LOCALAPPDATA%\TalkingMic\server.pem` and must never be copied to the phone. If the PC address changes, update it on the phone. If MIUI stops the transfer after you minimize the app, check the battery-saving settings for Talking Mic.

To build the app, install JDK 17, OpenSSL, the Linux Android SDK Platform 35 and Build Tools 35.0.0 in Ubuntu on WSL. Open WSL in the project root and set the path to the SDK. For a different tools version, set `BUILD_TOOLS_VERSION`.

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
LOCAL_APP_DATA=$(cmd.exe /c echo %LOCALAPPDATA% | tr -d '\r')
bash android/build.sh "$(wslpath "$LOCAL_APP_DATA")/TalkingMic"
```

On the first run the script creates a certificate for this PC and writes `TalkingMic.apk` to the project root. The APK contains the public certificate. The private key stays in `%LOCALAPPDATA%\TalkingMic\server.pem`. Do not share that file, the signing key `~/talking-runtime/android/signing.p12` or the `signpass` password. After replacing the certificate, rebuild the APK and install it again.

## Android microphone over ADB

The phone and the computer must be on the same trusted network. Talking receives sound separately from the PhoneBox stream, with no audio driver to install. You need Android 11 or later. Talking uses scrcpy-server 5.0.1: download [scrcpy for Windows](https://github.com/Genymobile/scrcpy/releases/tag/v5.0.1) of this version and unpack it to `bin\scrcpy-win64-v5.0.1` in the project root. An installed PhoneBox or FFmpeg does not need to be changed. Do not use Phone mic in PhoneBox at the same time as Talking.

1. Turn Listen off and choose PC microphone → Android over ADB. If your phone is already in the list, select it and go to step 4.
2. On the phone, open Developer options → Wireless debugging → Pair device with pairing code. Enter the IP:port and the six-digit code in the matching Talking fields and press Create pair («Создать пару»). Do not send the code in chat. Pairing gives the PC Android debugging rights.
3. Return to the main Wireless debugging screen. If the device does not appear after you press Refresh («Обновить»), enter the address from that screen in the phone address field and press Connect («Подключить»). The connection port differs from the pairing port.
4. Press Select («Выбрать»), unlock the phone and turn Listen on. When Talking shows that it is waiting for the wake word, say "DeepSeek, what is two plus two". F8 is available for manual dictation. If the connection is lost, reception turns off, and the PC microphone is not switched on automatically.

To capture sound, Talking copies a verified scrcpy-server to `/data/local/tmp/talking-mic-5.0.1.jar` on the selected phone and runs it without video or control. The sound travels over ADB, and GigaAM recognizes the speech on the PC. The PC microphone is selected each time the app starts. To revoke debugging access, remove the PC from the paired devices on Android. This may also affect PhoneBox if it uses the same pairing.
