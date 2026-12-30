# Loudness Normalizer

[English](README.md)

Şarkılarını aynı ses seviyesine getiren Windows uygulaması. Böylece şarkı değişince sesi açıp kısman gerekmez. Şarkının en yüksek tepesine değil, kulağa ne kadar yüksek geldiğine bakar (EBU R128, LUFS).

![Farklı seviyelerdeki sekiz şarkı](docs/before.tr.png)

## İndir

Son sürüm [Releases](../../releases/latest) sayfasında:

- `LoudnessNormalizer-x.y.z-setup.exe` uygulamayı kurar. Yönetici izni istemez.
- `LoudnessNormalizer-x.y.z-portable.zip` kurulmadan çalışır.

Uygulama imzalı olmadığı için Windows SmartScreen ilk açılışta uyarabilir. **Ek bilgi**, ardından **Yine de çalıştır** seç. İndirdiğin dosyayı sürüm sayfasındaki `SHA256SUMS.txt` ile karşılaştırabilirsin.

64 bit Windows 10 veya 11 gerekir. Kurulumsuz sürüm için [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) de gerekir; Windows 11'de hazır gelir.

## Kullanım

1. Şarkıları veya klasörleri pencereye bırak.
2. Hazır seviyelerden birini seç ya da hedefi -20 ile -5 LUFS arasında kaydır.
3. MP3 (320 kbps), FLAC, OGG veya WAV seç. İstersen çıktı klasörünü de belirle.
4. **Normalize et** düğmesine bas.

MP3, FLAC, OGG Vorbis, WAV, AIFF ve M4A (AAC, ALAC) açılır. Opus ve WMA henüz desteklenmiyor.

## Bilmen gerekenler

- **Orijinal dosyalar değişmez.** Başka klasör seçmezsen yeni dosyalar kaynağın yanındaki `Normalized` klasörüne yazılır. Var olan dosyaların üzerine yazılmaz.
- **Etiketler ve kapak resmi korunur.** Eski ReplayGain etiketleri artık geçerli olmadığı için kopyalanmaz.
- **Tepeler 0 dBTP'nin altında kalır.** Tavanı -1 dBTP olan limiter yalnızca gerektiğinde çalışır. MP3 ve OGG dosyaları yazıldıktan sonra yeniden okunup kontrol edilir.
- **Çok yüksek hedeflerin bedeli var.** -8 LUFS ve üstünde limiter müziği duyulur biçimde ezebilir, bazı şarkılar -5'e ulaşamaz. Uygulama önceden uyarır ve ulaşılan gerçek seviyeyi gösterir.
- **Mono dosyalar iki hoparlörden çalındığı gibi ölçülür.** Bunu yapmayan ölçerler bu dosyaları 3 LU düşük gösterir.
- **Her şey bilgisayarında çalışır.** Şarkılar hiçbir yere yüklenmez.

Dört çekirdekli Intel i5-6600K'da 4 dakikalık 50 MP3'ün ölçümü 17 saniye, dönüştürülmesi 2 dakika 48 saniye sürdü.

## Kaynaktan derleme

Adımlar [İngilizce README](README.md#build-it-yourself) içinde.

## Lisans

[MIT](LICENSE). Uygulamadaki diğer açık kaynak yazılımlar [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) dosyasında. MP3 kodlaması LGPL lisanslı [LAME](https://lame.sourceforge.io) ile yapılır.
