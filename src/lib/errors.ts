import {errorText} from './api';

export type UserError = {summary:string;nextStep:string;detail:string};
type Lang = 'en'|'tr';
const examples:{match:RegExp;en:[string,string];tr:[string,string]}[]=[
  {match:/Minecraft server stopped unexpectedly|Minecraft sunucusu beklenmedik şekilde kapandı/i,
   en:['Minecraft server stopped unexpectedly','Open the server page and review the exit report and recent console messages.'],
   tr:['Minecraft sunucusu beklenmedik şekilde kapandı','Sunucu sayfasındaki kapanış raporunu ve konsoldaki son mesajları incele.']},
  {match:/MOBS_ERR:JAVA_NOT_FOUND:|Java çalıştırılamadı|Java (?:not found|executable.*not found)|No such file or directory.*java/i,
   en:['Java could not be started','Install a compatible Java runtime or select its actual executable path in server settings.'],
   tr:['Java başlatılamadı','Uyumlu Java kur veya sunucunun Java çalıştırılabilir dosyasının doğru yolunu seç.']},
  {match:/MOBS_ERR:JAVA_INCOMPATIBLE:|için en az Java|requires Java.*newer|UnsupportedClassVersionError/i,
   en:['Java version does not match the server','Use a Java installation meeting the Minecraft version requirement, then retry.'],
   tr:['Java sürümü sunucuyla uyumlu değil','Minecraft sürümünün gerektirdiği Java sürümünü seçip tekrar dene.']},
  {match:/MOBS_ERR:JAVA_UNKNOWN:|Cannot verify Java requirement/i,
   en:['Java requirement cannot be verified','Connect to the internet once so MOBS can retrieve this Minecraft version’s official metadata.'],
   tr:['Gerekli Java sürümü doğrulanamadı','Bu Minecraft sürümü için resmî bilgileri almak üzere internete bağlanıp tekrar dene.']},
  {match:/eula\.txt|Minecraft EULA kabul edilmemiş|EULA not accepted/i,
   en:['Minecraft EULA not accepted','Review the official EULA and accept it in the server folder before starting.'],
   tr:['Minecraft EULA kabul edilmemiş','Resmî EULA metnini inceleyip sunucu klasöründe kabul etmeden sunucu başlatılamaz.']},
  {match:/Sunucu başlatma dosyası bulunamadı|launch file.*not found|launch target.*missing/i,
   en:['Server launch file is missing','Check that the server installation completed and the configured JAR or arguments file exists.'],
   tr:['Sunucunun başlatma dosyası eksik','Kurulumun tamamlandığını ve JAR veya argüman dosyasının mevcut olduğunu kontrol et.']},
  {match:/Address already in use|failed to bind to port|port is in use|BindException/i,
   en:['Server port is already in use','Stop the other application using the port or change server-port in server.properties.'],
   tr:['Sunucunun portu kullanımda','Aynı portu kullanan diğer uygulamayı kapat veya server.properties içindeki server-port değerini değiştir.']},
  {match:/Permission denied|Access is denied|EACCES|AccessDeniedException|erişim reddedildi/i,
   en:['File access was denied','Review file permissions and the server folder location; do not run MOBS as administrator unnecessarily.'],
   tr:['Dosya erişimine izin verilmedi','Sunucu klasörü izinlerini kontrol et; gerekmedikçe MOBS’u yönetici olarak çalıştırma.']},
  {match:/File operations busy|Backup lock busy|automatic backup is still pending|still pending/i,
   en:['Another server file operation is running','Let the current backup or file operation finish, then retry.'],
   tr:['Başka bir dosya işlemi sürüyor','Devam eden yedekleme veya dosya işlemi bittikten sonra tekrar dene.']},
  {match:/Database busy|Database locked|Veritabanı meşgul|database is locked/i,
   en:['Server database is busy','Try again after the ongoing operation completes.'],
   tr:['Sunucu veritabanı meşgul','Çalışan işlem tamamlandıktan sonra tekrar dene.']},
  {match:/Previous server exit has just been processed|server exit.*retry start/i,
   en:['Previous server exit detected','Review the server exit report, then press Start again.'],
   tr:['Önceki sunucu kapanışı algılandı','Kapanış raporunu kontrol edip yeniden Başlat’a bas.']},
  {match:/Sunucu zaten çalışıyor|Server already running/i,
   en:['Server is already running','Use the running server controls instead of starting a second process.'],
   tr:['Sunucu zaten çalışıyor','Yeni işlem başlatmak yerine çalışan sunucunun kontrollerini kullan.']},
  {match:/timed out|timeout|Bağlantı kurulamadı|connection refused|network error|dns error/i,
   en:['Network request failed','Check the connection and try again. Official services may be temporarily unavailable.'],
   tr:['Ağ isteği başarısız','Bağlantını kontrol edip tekrar dene. Resmî servisler geçici olarak erişilemiyor olabilir.']},
];
export function explainError(error:unknown,language:Lang):UserError {
  const detail=errorText(error);
  const hit=examples.find(item=>item.match.test(detail));
  if(hit){const [summary,nextStep]=hit[language];return {summary,nextStep,detail};}
  return language==='tr'
    ?{summary:'İşlem tamamlanamadı',nextStep:'Teknik ayrıntıyı incele; sorun tekrarlanırsa konsol günlüğünü kontrol et.',detail}
    :{summary:'Operation could not be completed',nextStep:'Review the technical details and server console log before retrying.',detail};
}
