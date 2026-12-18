Feature: Release hardening
  Scenario: A publisher cannot be verified
    Given the release candidate lacks a trusted publisher signature
    When the maintainer checks it for distribution
    Then the candidate is blocked from release

  Scenario: Upgrade stops during file replacement
    Given a developer has a checkout in quarantine
    When the upgrade stops during program replacement
    Then the saved catalog remains intact
    And the developer can install to a fresh directory
    And the original checkout can still be recovered

  Scenario: First launch on a clean computer
    Given a Windows computer with the required runtimes
    When a developer installs Projectarium for the first time
    Then the desktop opens an empty library
    And the command line can read that same library
