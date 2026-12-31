<div align="center">

# Diskopolis

**Diskini 3D bir şehir olarak gez.**
Klasörler mahalle, dosyalar bina; en yüksek kule de diskini en çok dolduran dosya.

[Özellikler](#özellikler) · [İndir](#indir) · [Kontroller](#kontroller) · [Gizlilik](#gizlilik) · [Lisans](#lisans) · [English](README.md)

[![CI](../../actions/workflows/ci.yml/badge.svg)](../../actions/workflows/ci.yml)

![Örnek şehrin üzerinde gece uçuşu](docs/flight.gif)

</div>

Klasör boyutu listesi sana sayıları söyler. Şehir ise şekli gösterir: unutulmuş bir sanal makine olan yalnız gökdelen, telefon fotoğraflarından oluşan uçsuz bucaksız banliyö, `node_modules` yüzünden yeşile bürünmüş semt. Görürsün, tıklarsın, toparlarsın.

Rust ile yazıldı. Windows, macOS ve Linux için tek küçük program; Türkçe ve İngilizce.

## Özellikler

### Yerin nereye gittiğini gör

- **Binanın hacmi dosyanın boyutudur.** İki kat büyük dosya, iki kat büyük binadır.
- **Renk dosya türüdür.** Video, fotoğraf, müzik, belge, arşiv, kod, oyun, disk kalıbı, veri. Bir türe tıkla, yalnızca o dosyalar aydınlansın.
- **İçeri gir.** Mahalleye çift tıkla, o klasör şehrin tamamı olsun. Sokak tabelaları nerede olduğunu söyler.
- **En yüksek kuleler.** En büyük on dosya bir tık uzağında. Kamera oraya uçar ve önü açık bir açı bulur.
- **Gece, akşamüstü ve gündüz**; ışıklı pencereler, trafik ve suya yansıyan siluet.

### Ne büyüdü?

"Geçen ay 80 GB boştu, nereye gitti?" Diskopolis her taramayı hatırlar ve farkı gösterir:

- **Yeşil ve vinçli:** o günden beri gelen
- **Sarı katlar:** büyüyen dosyanın üstüne eklenen kısım
- **Mavi:** eskisinden küçük
- **Çevrili kırmızı arsa:** burada bir şey vardı, artık yok

Yalnızca sonuncuyla değil, eski taramalardan istediğinle karşılaştırabilirsin.

![Yeni binalar yeşil, büyüyenler sarı, gerisi karanlık](docs/changes-tr.png)

### Aradığını bul

`Ctrl+F` ile yazmaya başla. Uyan binalar parlar, şehrin geri kalanı kararır.

| Yaz | Bulur |
|---|---|
| `tatil` | adında bu geçenler; büyük küçük harf ve Türkçe karakter fark etmez (`odev`, `Ödev`i bulur) |
| `.mp4 >1gb` | 1 GB'tan büyük videolar |
| `>500mb <2gb` | iki boyut arasındaki dosyalar |

### Pişman olmadan temizle

- Binaları **yıkım listesine** ekle, toplamda ne kadar yer açacağını gör, hepsini tek onayla gönder.
- Dosyalar yalnızca **çöp kutusuna** gider. Kutuyu boşaltana kadar geri alabilirsin.
- Sistem klasörlerine, kurulu programlara ve ana kişisel klasörlerine **dokunulmaz**.

### Disk karnesi

Şehrinin paylaşmalık posteri: lakabı, ne kadar büyüdüğü, en hareketli yılın, neyin tozlandığı ve kaç belgenin "final" olduğunu iddia ettiği. Kutuyu işaretlemedikçe dosya adları postere yazılmaz.

<img src="docs/report-tr.png" width="380" alt="Oyun Metropolü başlıklı disk karnesi">

## İndir

[Releases](../../releases) sayfasından:

| Sistem | Dosya |
|---|---|
| **Windows** | `diskopolis-setup.exe` programı kurar, Başlat menüsüne ve masaüstüne kısayol koyar, klasör ve disklerin sağ tık menüsüne *Diskopolis'te gez* ekler. Yönetici izni istemez; istemediğin eklentinin işaretini kaldırabilirsin. |
| Windows, kurulumsuz | `diskopolis-windows-x64.zip`: aç ve çalıştır |
| macOS | Apple işlemcili Mac için `diskopolis-macos-arm64.tar.gz`, Intel için `diskopolis-macos-x64.tar.gz` |
| Linux | `diskopolis-linux-x64.tar.gz` |

Programlar imzalı olmadığı için Windows SmartScreen ve macOS Gatekeeper ilk açılışta onay ister.

Önce denemek istersen açılış ekranında **örnek şehir** var: hiçbir dosya gerçek değil, istediğini yıkabilirsin.

Kendin derlemek için [Rust](https://rustup.rs) 1.95 veya üstü yeterli:

```sh
cargo run --release              # klasörü pencereden seç
cargo run --release -- --demo    # örnek şehir
cargo run --release -- D:\Oyunlar
```

## Kontroller

| | |
|---|---|
| Sürükle | döndür |
| Sağ tuşla sürükle ya da `W` `A` `S` `D` | gez |
| Tekerlek ya da `+` `-` | yaklaş, uzaklaş |
| Tıkla | bu bina ne? |
| Çift tıkla | mahalleye gir ya da dosyaya uç |
| `Ctrl+F` | ara |
| `X` | yıkım listesine ekle ya da çıkar |
| `Del` | çöp kutusuna taşı (önce sorar) |
| `Backspace` | üst klasör |
| `F5` | yeniden tara |
| `N` | gece, gündüz, akşamüstü |
| `T` | trafiği aç, kapat |
| `Home` | kuşbakışı |
| `F1` | bu liste, programın içinde |

## Gizlilik

Hesap yok, telemetri yok, internet bağlantısı yok. Tarayıcı ad, boyut ve tarih okur; dosyalarını açmaz.

*Ne büyüdü?* için her taramanın küçük bir özeti bilgisayarında kalır: 1 MB ve üstündeki her şeyin adı ve boyutu. Aynı panelden silebilirsin. Windows'ta yeri `%LOCALAPPDATA%\Diskopolis\history`. Dil, günün saati ve pencere boyutu da yanındaki `settings.txt` dosyasında durur.

Bilinen sınırlar, kodun yapısı ve katkı önerileri [İngilizce README](README.md) içinde.

## Lisans

Telif hakkı © 2026 Hüseyin Kutsi Balcı ve katkıda bulunanlar. [GNU Genel Kamu Lisansı v3.0 veya sonrası](LICENSE) ile özgür yazılım.

Kısacası: kullan, incele, değiştir, paylaş. Bir kopyasını ya da değiştirilmiş halini dağıtırsan telif bildirimlerini korumalı, neyi değiştirdiğini belirtmeli ve kaynak kodunu aynı lisansla açmalısın. Kapalı kaynaklı bir ürüne dönüştürülemez. Bağlayıcı olan lisansın tam metnidir.

Kendi sürümünü yayınlarsan lütfen ona kendi adını ve simgesini ver, karışmasın.

Barlow yazı tipi [SIL Open Font License](assets/fonts/OFL.txt) altındadır.
