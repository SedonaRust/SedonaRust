import java.io.*;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.time.*;
import java.time.zone.*;
import java.util.*;
import java.util.zip.GZIPOutputStream;
import sedona.util.Abstime;

/**
 * Differential test data for the zone handling of the Rust port (tests/zone_differential.rs):
 * runs the ORIGINAL sedona.util.Abstime from sedona.jar with every Java zone id as the
 * default zone and records what it prints.
 *
 * usage:
 *   javac -cp reference/sedona/lib/sedona.jar -d /tmp/gzt crates/sedona/tests/java/GenZoneTest.java
 *   java -Duser.language=en -Duser.country=US -cp reference/sedona/lib/sedona.jar:/tmp/gzt \
 *        GenZoneTest crates/sedona/tests/data
 *
 * Writes:
 *   zone_abstime.txt.gz  id, millis, Abstime.toString() with that id as the default zone
 *                        (TimeZone.setDefault before the Abstime is made: its formatter takes
 *                        the default zone when it is constructed), Abstime.make(millis,
 *                        zone).encode(), Env.timestamp's format ("dd-MMM-yyyy HH:mm") and
 *                        the zone's total offset (TimeZone.getOffset, from the JDK's tzdb)
 *   zone_names.txt.gz    (alone: GenZoneTest --names-data dir) for each of LOCALES, from a JVM with it as the default locale
 *                        (-Duser.language etc.): locale, id, the short standard and daylight
 *                        names (TimeZone.getDisplayName, which is what SimpleDateFormat's 'z'
 *                        calls: checked here against SimpleDateFormat itself for 2024's
 *                        instants), and "fmt" lines: the "HH:mm:ss dd-MMM-yy z" and
 *                        "dd-MMM-yyyy HH:mm" formats of a few instants
 *   zone_offsets.txt.gz  (alone: GenZoneTest --offsets dir) for one id of each set of equal
 *                        rules: "=id", then the seconds since the previous line's instant (the
 *                        first: since the epoch), TimeZone.getOffset and the calendar's
 *                        DST_OFFSET in seconds (what decides SimpleDateFormat's daylight name) at each
 *                        transition from 1899 to 2110 (and a second before), and at the 1st
 *                        and 15th of each month from 2020 to 2030 (of January and July to 2110)
 *   zone_env.txt         (alone: GenZoneTest --env dir) TZ value, then what a fresh JVM started with that TZ (and no
 *                        user.timezone) has as default zone id, toString and encode
 */
public class GenZoneTest
{
  // instants that every zone is checked at (0 is Abstime's null)
  static final String[] DATES = {
    "-1000-06-15T12:00:00Z", "0001-01-01T00:00:00Z", "1582-10-04T12:00:00Z", "1582-10-15T12:00:00Z",
    "1800-01-01T00:00:00Z", "1883-11-18T17:00:00Z", "1900-01-01T00:00:00Z", "1901-12-13T20:45:52Z",
    "1918-07-01T12:00:00Z", "1942-07-01T12:00:00Z", "1945-08-15T12:00:00Z", "1960-01-15T12:00:00Z",
    "1960-07-15T12:00:00Z", "1975-01-15T12:00:00Z", "1976-07-15T12:00:00Z", "1990-01-15T12:00:00Z",
    "1990-07-15T12:00:00Z", "2000-02-29T12:34:56.789Z", "2006-07-15T12:00:00Z", "2024-01-15T12:00:00Z",
    "2024-07-15T12:00:00Z", "2025-03-30T00:59:59.999Z", "2037-07-15T12:00:00Z", "2038-01-19T03:14:08Z",
    "2050-01-15T12:00:00Z", "2050-07-15T12:00:00Z", "2100-07-15T12:00:00Z", "3000-01-15T12:00:00Z",
    "9999-12-31T23:59:59.999Z",
  };
  static final long[] MILLIS = { 0, 1, -1, 1000, -86_400_000, 86_399_999, 1_000_000_000_000_000L, -1_000_000_000_000_000L };

  static final String[] LOCALES = {
    "en-US", "en", "en-CA", "en-GB", "en-AU", "en-IN", "en-150", "en-XX", "und", "de-DE", "de-US", "de-AT",
    "fr", "fr-CA", "fr-JP", "ja-JP", "ja-JP-u-ca-japanese-x-lvariant-JP", "th-TH-u-nu-thai-x-lvariant-TH",
    "zh-CN", "zh-TW", "zh-HK", "zh-SG", "zh-MY", "zh-US", "zh-Hant-HK", "zh-Hans", "zh", "zh-Hant", "ar-EG", "he-IL", "id-ID", "nb-NO", "nn-NO",
    "no-NO", "sr-Latn-RS", "sr-RS", "pt-BR", "pt-PT", "es-419", "es-MX", "es-XX", "ko-KR", "ru-RU", "xx", "xx-YY",
    // CLDR language aliases (sh -> sr-Latn for the zone names)
    "sh-RS", "sh", "sh-BA", "tl-PH", "mo-MD", "jw-ID", "cnr-ME", "scc-RS", "scr-HR", "drw-AF", "scr", "drw", "mo",
  };

  // TZ values checked through a fresh JVM (deterministic ones: no POSIX rule with daylight time)
  static final String[] TZ_VALUES = {
    "America/Sao_Paulo", ":Europe/Paris", "America/New_York", "Asia/Kolkata", "Asia/Calcutta", "US/Eastern",
    "EST", "EST5EDT", "UTC", "GMT", "Etc/GMT+3", "GMT+5", "GMT-03:30", "GMT+0", "GMT-00:00", "Foo/Bar",
    "posix/Asia/Tokyo", "/usr/share/zoneinfo/Asia/Tokyo", "JST-9", "<+0330>-3:30", "Europe/Dublin",
    "Australia/Lord_Howe", "Pacific/Chatham", "Asia/Kathmandu", "SystemV/EST5EDT", "PST", "asia/tokyo",
    // custom ids with seconds (JDK 21's parseCustomTimeZone), valid and not
    "GMT+05:30:15", "GMT+05:30:00", "GMT-00:00:00", "GMT+12:00:00", "GMT+00:00:01", "GMT-1:2:3", "GMT+05:30:5",
    "GMT+05:30:60", "GMT+05:30:", "GMT+:30",
    // the C library's offset as a custom id: 24 hours or more falls back to GMT, seconds only
    "UTC+25", "GMT+24", "GMT-24", "XYZ+25", "XYZ-24", "XYZ+24:00:01", "XYZ-0:00:30", "ABC-1:5:60",
    // the C library's reading of TZ: empty and short POSIX names, any character but digits
    // ',' '+' '-' in a name, relative paths, a lone ':', a device
    ":", "AB-1", "A-1", "5", "Etc/GMT+14", "Etc/GMT-15", "systemv/ast4", "../zoneinfo/Asia/Tokyo",
    "Asia/../Asia/Tokyo", "/dev/zero", "a.b-3", "<>-1", ":JST-9", "::Asia/Tokyo", ":/usr/share/zoneinfo/Asia/Tokyo",
  };

  public static void main(String[] args) throws Exception
  {
    if (args.length == 2 && args[0].equals("--probe"))
    {
      long m = Long.parseLong(args[1]);
      TimeZone tz = TimeZone.getDefault();
      System.out.println(tz.getID() + "\t" + Abstime.make(m).toString() + "\t" + Abstime.make(m, tz).encode());
      return;
    }
    if (args.length == 1 && args[0].equals("--names"))
    {
      names();
      return;
    }
    if (args.length == 2 && args[0].equals("--env"))
    {
      env(new File(args[1]));
      return;
    }
    if (args.length == 2 && args[0].equals("--names-data"))
    {
      namesData(new File(args[1]));
      return;
    }
    if (args.length == 2 && args[0].equals("--offsets"))
    {
      offsets(new File(args[1]));
      return;
    }
    File dir = new File(args[0]);
    String[] ids = TimeZone.getAvailableIDs();
    Arrays.sort(ids);

    try (PrintWriter out = gz(new File(dir, "zone_abstime.txt.gz")))
    {
      for (String id : ids)
      {
        TimeZone tz = TimeZone.getTimeZone(id);
        TimeZone.setDefault(tz);
        for (long m : instants(id)) out.println(id + "\t" + m + "\t" + line(m, tz));
      }
      // fixed offset zones that are not Java ids: custom ids and Abstime's SimpleTimeZone
      for (TimeZone tz : new TimeZone[] {
        TimeZone.getTimeZone("GMT+05:30"), TimeZone.getTimeZone("GMT-8"), TimeZone.getTimeZone("GMT-0000"),
        TimeZone.getTimeZone("GMT+00:00"), new SimpleTimeZone(-4 * 3_600_000, "Offset"),
        new SimpleTimeZone(0, "Offset"), new SimpleTimeZone(19_800_000, "Offset") })
      {
        TimeZone.setDefault(tz);
        for (long m : instants("UTC")) out.println("custom:" + tz.getID() + ":" + tz.getRawOffset() + "\t" + m + "\t" + line(m, tz));
      }
    }

    namesData(dir);
    env(dir);
    offsets(dir);
  }

  /** zone_names.txt.gz (also alone: GenZoneTest --names-data dir) */
  static void namesData(File dir) throws Exception
  {
    try (PrintWriter out = gz(new File(dir, "zone_names.txt.gz")))
    {
      // one JVM per locale, with it as the default (see GenZoneNames on why)
      for (String tag : LOCALES)
      {
        Locale l = Locale.forLanguageTag(tag);
        ProcessBuilder pb = new ProcessBuilder(System.getProperty("java.home") + "/bin/java",
          "-Duser.language=" + l.getLanguage(), "-Duser.script=" + l.getScript(), "-Duser.country=" + l.getCountry(),
          "-Duser.variant=" + l.getVariant(), "-Dstdout.encoding=UTF-8",
          "-cp", System.getProperty("java.class.path"), "GenZoneTest", "--names");
        pb.redirectError(ProcessBuilder.Redirect.INHERIT);
        Process p = pb.start();
        String r = new String(p.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
        if (p.waitFor() != 0) throw new Exception(tag);
        out.print(r);
      }
    }
  }

  /** zone_offsets.txt.gz (also alone: GenZoneTest --offsets dir) */
  static void offsets(File dir) throws Exception
  {
    String[] ids = TimeZone.getAvailableIDs();
    Arrays.sort(ids);
    List<ZoneRules> seen = new ArrayList<>();
    long from = Instant.parse("1899-01-01T00:00:00Z").getEpochSecond();
    long to = Instant.parse("2111-01-01T00:00:00Z").getEpochSecond();
    try (PrintWriter out = gz(new File(dir, "zone_offsets.txt.gz")))
    {
      for (String id : ids)
      {
        TimeZone tz = TimeZone.getTimeZone(id);
        ZoneRules zr = tz.toZoneId().getRules();
        if (seen.contains(zr)) continue;
        seen.add(zr);
        TreeSet<Long> at = new TreeSet<>();
        Instant t = Instant.ofEpochSecond(from);
        while (true)
        {
          ZoneOffsetTransition next = zr.nextTransition(t);
          if (next == null || next.toEpochSecond() > to) break;
          at.add(next.toEpochSecond() * 1000 - 1000);
          at.add(next.toEpochSecond() * 1000);
          t = next.getInstant();
        }
        for (int y=2020; y<=2110; ++y)
          for (int mo=1; mo<=12; ++mo)
            if (y <= 2030 || mo == 1 || mo == 7)
            {
              at.add(LocalDateTime.of(y, mo, 1, 12, 0).toInstant(ZoneOffset.UTC).toEpochMilli());
              at.add(LocalDateTime.of(y, mo, 15, 12, 0).toInstant(ZoneOffset.UTC).toEpochMilli());
            }
        out.println("=" + id);
        GregorianCalendar c = new GregorianCalendar(tz);
        long prev = 0;
        for (long m : at)
        {
          c.setTimeInMillis(m);
          out.println((m - prev) / 1000 + "\t" + tz.getOffset(m) / 1000 + "\t" + c.get(Calendar.DST_OFFSET) / 1000);
          prev = m;
        }
      }
    }
  }

  /** zone_env.txt (also alone: GenZoneTest --env dir) */
  static void env(File dir) throws Exception
  {
    try (PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(dir, "zone_env.txt")), StandardCharsets.UTF_8)))
    {
      String java = System.getProperty("java.home") + "/bin/java";
      long m = Instant.parse("2024-07-15T12:00:00Z").toEpochMilli();
      for (String tz : TZ_VALUES)
      {
        ProcessBuilder pb = new ProcessBuilder(java, "-Duser.language=en", "-Duser.country=US",
          "-cp", System.getProperty("java.class.path"), "GenZoneTest", "--probe", "" + m);
        pb.environment().put("TZ", tz);
        pb.redirectErrorStream(true);
        Process p = pb.start();
        String r = new String(p.getInputStream().readAllBytes(), StandardCharsets.UTF_8).trim();
        if (p.waitFor() != 0) throw new Exception(tz + ": " + r);
        out.println(tz + "\t" + m + "\t" + r);
      }
    }
  }

  /**
   * The names of every id and a few whole formats in the default locale of this JVM, through
   * new SimpleDateFormat(pattern) as the tools use it.
   */
  static void names() throws Exception
  {
    PrintStream out = System.out;
    Locale l = Locale.getDefault(Locale.Category.FORMAT);
    String key = l.getLanguage() + "-" + l.getScript() + "-" + l.getCountry() + "-" + l.getVariant();
    String[] ids = TimeZone.getAvailableIDs();
    Arrays.sort(ids);
    long[] probe = { Instant.parse("2024-01-15T12:00:00Z").toEpochMilli(), Instant.parse("2024-07-15T12:00:00Z").toEpochMilli() };
    for (String id : ids)
    {
      TimeZone tz = TimeZone.getTimeZone(id);
      // the daylight states the zone has in 2024 through SimpleDateFormat itself, both
      // through getDisplayName (what SimpleDateFormat calls)
      for (long m : probe)
      {
        SimpleDateFormat f = new SimpleDateFormat("z");
        f.setTimeZone(tz);
        String want = tz.getDisplayName(tz.inDaylightTime(new Date(m)), TimeZone.SHORT, l);
        if (!f.format(new Date(m)).equals(want)) throw new Exception(key + " " + id + " " + m + ": " + f.format(new Date(m)) + " != " + want);
      }
      out.println(key + "\t" + id + "\t" + tz.getDisplayName(false, TimeZone.SHORT, l) + "\t" + tz.getDisplayName(true, TimeZone.SHORT, l));
    }
    // the whole formats, with the locale's month names and digits (the port has only the
    // Gregorian calendar)
    if (!Calendar.getInstance(l).getCalendarType().equals("gregory")) return;
    for (String id : new String[] { "America/New_York", "Europe/Paris", "Asia/Kolkata", "GMT" })
    {
      for (int month=1; month<=12; ++month)
      {
        long m = Instant.parse(String.format(Locale.ROOT, "2024-%02d-05T21:07:09Z", month)).toEpochMilli();
        SimpleDateFormat f = new SimpleDateFormat("HH:mm:ss dd-MMM-yy z");
        SimpleDateFormat ts = new SimpleDateFormat("dd-MMM-yyyy HH:mm");
        f.setTimeZone(TimeZone.getTimeZone(id));
        ts.setTimeZone(TimeZone.getTimeZone(id));
        out.println("fmt\t" + key + "\t" + id + "\t" + m + "\t" + f.format(new Date(m)) + "\t" + ts.format(new Date(m)));
      }
    }
  }

  static String line(long m, TimeZone tz)
  {
    SimpleDateFormat ts = new SimpleDateFormat("dd-MMM-yyyy HH:mm"); // Env.timestamp
    return Abstime.make(m).toString() + "\t" + Abstime.make(m, tz).encode() + "\t" + ts.format(new Date(m))
      + "\t" + tz.getOffset(m);
  }

  static List<Long> instants(String id)
  {
    TreeSet<Long> r = new TreeSet<>();
    for (long m : MILLIS) r.add(m);
    for (String d : DATES) r.add(Instant.parse(d).toEpochMilli());
    // around the zone's transitions: the first two after 2024 and two in the 1970s
    ZoneRules zr = TimeZone.getTimeZone(id).toZoneId().getRules();
    for (String from : new String[] { "2024-01-01T00:00:00Z", "1975-01-01T00:00:00Z" })
    {
      Instant t = Instant.parse(from);
      for (int i=0; i<2; ++i)
      {
        ZoneOffsetTransition next = zr.nextTransition(t);
        if (next == null) break;
        long at = next.getInstant().toEpochMilli();
        r.add(at - 1);
        r.add(at);
        t = next.getInstant();
      }
    }
    return new ArrayList<>(r);
  }

  static PrintWriter gz(File f) throws IOException
  {
    return new PrintWriter(new OutputStreamWriter(new GZIPOutputStream(new FileOutputStream(f)), StandardCharsets.UTF_8));
  }
}
