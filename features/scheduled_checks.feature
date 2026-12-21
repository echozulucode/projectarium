@PA-I66 @PA-I67
Feature: Scheduled background checks
  As a developer who keeps working while Projectarium is open
  I want changed projects rechecked together at the next scheduled pass
  So that the desktop stays steady and saved results are not redone on every edit

  Scenario: An edit marks the project as changed without rechecking it
    Given a project with saved activity and build output sizes
    When the developer edits a file in that project
    Then the project is shown as changed since its last check
    And its earlier activity and size stay visible
    And no new activity or size check starts for it

  Scenario: A burst of writes is checked once
    Given a project with saved results
    When a build writes many files in that project
    And the next scheduled pass runs
    Then the project is checked once

  Scenario: An unchanged library stays idle
    Given every project matches its saved results
    When the next scheduled pass runs
    Then no project is checked again

  Scenario: A change is never trusted for cleanup
    Given a cleanup review is open for a project
    When a file inside an offered folder changes
    Then the review asks to be checked again before anything is removed

  Scenario: The developer checks changed projects now
    Given a project was edited since its last check
    When the developer asks to check changed projects now
    Then the project is checked without waiting for the scheduled pass

  Scenario: Changes carry across a restart
    Given a project was edited and not yet checked
    When the developer restarts Projectarium
    Then the project is checked once after the restart
