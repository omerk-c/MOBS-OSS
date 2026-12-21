# MOBS rc.5 — Sunucu bazında otomatik başlatma

**İki ayrı adım gerekir:**

1. `Sunucular > [sunucu] > Yapılandırma` bölümünde **MOBS açıldığında bu sunucuyu otomatik başlat** kutucuğunu aç. Her sunucu için ayrı; varsayılan `Kapalı`.
2. İşletim sisteminde **MOBS uygulamasını** oturum açıldığında otomatik çalıştır. Bu kutucuk işletim sisteminin otomatik başlatma ayarını değiştirmez.

## Linux / KDE Plasma

MOBS AppImage'ını `~/Applications/` altında sabit tut ve `~/.config/autostart/mobs.desktop` dosyasının doğru AppImage yolunu gösterdiğinden emin ol. KDE'de **Sistem Ayarları > Otomatik Başlat** üzerinden kontrol edebilirsin. Uygulamanın simgesi masaüstü ve menü kısayolundan bağımsızdır.

## Windows

MOBS'u oturum açılışında başlatmak için Windows'un Başlangıç Uygulamaları / Başlangıç klasörü seçeneklerini kullan. Uygulama çalıştırıldığında aynı sunucu bazlı ayarlar geçerlidir.

## Davranış ve güvenlik

- Seçenek ancak **bir sonraki MOBS açılışında** otomatik başlatır; kutuyu işaretlemek çalışan uygulamada sunucuyu anında açmaz.
- Sunucuyu normal şekilde başlatmanın tüm Java/EULA/başlatma dosyası ve yedek kilidi kontrolleri aynen çalışır.
- Hata olursa konsol geçmişinde `Auto-start failed` satırı görünür. Sonsuz yeniden başlatma döngüsü yoktur.
- Silinen veya arşivlenen sunucular otomatik açılmaz; arşivden geri getirilen sunucularda tercih varsayılan olarak kapalıdır.
- MOBS kapatılırsa sunucu yönetim oturumu ve konsol bağlantısı kesilir; sunucuyu önce **Durdur** düğmesiyle kapatmanı öneriyoruz.
- **Aynı MOBS veritabanıyla birden fazla MOBS penceresini/örneğini aynı anda çalıştırma.** Mevcut sürümde ayrı masaüstü uygulama örnekleri arasında tek-örnek garantisi yoktur.
- Otomatik başlatma bilgisayar uykudayken veya kapalıyken sunucuyu çalıştırmaz; yalnızca kullanıcı oturumuna giriş yapılıp MOBS başlatıldığında çalışır.
- PRIVATE sürümündeki offline-mode değişikliği yalnızca PRIVATE kaynak kodundadır; normal sürümde kilit korunur.

Test: MOBS'u sistemde otomatik başlatmaya ekledikten sonra bu sunucunun kutusunu aç, uygulamayı tamamen kapat, oturumu kapatıp tekrar aç. Java, sunucu konsolu ve bağlantı durumunu doğrula. Dünyanın ayrı yedeğini al.
