# Keep the UniFFI generated classes and JNA out of shrinking surprises.
-keep class id.geoforcecare.ffi.** { *; }
-keep class com.sun.jna.** { *; }
