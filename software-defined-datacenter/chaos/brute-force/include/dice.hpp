#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <ranges>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>

namespace brute_force {

class dice {
public:
    using seed_type = std::array<std::uint64_t, 4>;

    [[nodiscard]] static dice from_kernel();
    [[nodiscard]] static dice from_seed(const seed_type& seed);
    [[nodiscard]] static dice from_hex(std::string_view hex);

    dice(const dice&) = delete;
    dice& operator=(const dice&) = delete;
    dice(dice&&) = delete;
    dice& operator=(dice&&) = delete;

    [[nodiscard]] std::uint64_t next();
    [[nodiscard]] std::uint64_t between(std::uint64_t low, std::uint64_t high);
    [[nodiscard]] double unit();
    [[nodiscard]] std::size_t weighted(std::span<const std::uint32_t> weights);
    [[nodiscard]] std::uint64_t heavy_tail(double alpha);
    [[nodiscard]] dice split();

    template <std::ranges::random_access_range R>
        requires std::ranges::sized_range<R>
    [[nodiscard]] decltype(auto) pick(R&& items)
    {
        const auto size = static_cast<std::uint64_t>(std::ranges::size(items));
        if (size == 0) {
            throw std::invalid_argument("pick from an empty list");
        }
        return *std::ranges::next(std::ranges::begin(items), static_cast<std::ranges::range_difference_t<R>>(between(0, size - 1)));
    }

    [[nodiscard]] const seed_type& seed() const;
    [[nodiscard]] std::string hex() const;

private:
    explicit dice(const seed_type& seed);
    void jump();

    seed_type seed_;
    seed_type state_;
};

}
