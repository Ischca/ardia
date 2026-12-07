#pragma once
#include <compare>
#include <cstdint>
namespace base {
class TimeDelta {
 public:
  static constexpr TimeDelta FromMilliseconds(double ms) {
    TimeDelta delta;
    delta.ms_ = ms;
    return delta;
  }
  constexpr double InMillisecondsF() const { return ms_; }
  auto operator<=>(const TimeDelta&) const = default;

 private:
  double ms_ = 0;
};
constexpr double kMillisecondsPerDay = 24.0 * 60 * 60 * 1000;
constexpr TimeDelta Days(int days) { return TimeDelta::FromMilliseconds(days * kMillisecondsPerDay); }
class Time {
 public:
  static inline double now_ms = 2'000'000'000'000.0;
  static Time Now() { return FromMillisecondsSinceUnixEpoch(now_ms); }
  static Time FromMillisecondsSinceUnixEpoch(double ms) {
    Time time;
    time.ms_ = ms;
    return time;
  }
  double InMillisecondsFSinceUnixEpoch() const { return ms_; }
  bool is_null() const { return ms_ == 0; }
  Time operator+(TimeDelta delta) const { return FromMillisecondsSinceUnixEpoch(ms_ + delta.InMillisecondsF()); }
  Time operator-(TimeDelta delta) const { return FromMillisecondsSinceUnixEpoch(ms_ - delta.InMillisecondsF()); }
  auto operator<=>(const Time&) const = default;

 private:
  double ms_ = 0;
};
}
